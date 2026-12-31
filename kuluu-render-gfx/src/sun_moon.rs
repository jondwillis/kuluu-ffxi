use std::f32::consts::PI;

use bevy::prelude::*;

pub use kuluu_render_core::vana_time::moon_phase_label;
use kuluu_render_core::vana_time::{
    moon_phase_name, EARTH_EPOCH_UNIX, MOON_CYCLE_VANA_DAYS, MOON_PHASE_OFFSET,
};

#[derive(Component)]
pub struct IsSun;

#[derive(Component)]
pub struct IsMoon;

#[derive(Component)]
pub struct SunDisc;

#[derive(Component)]
pub struct MoonDisc;

/// Distance the celestial discs ride at, inside the
/// [`crate::skybox::SKYBOX_RADIUS`] dome so they depth-sort in front of it.
/// Fixed, not frustum-derived: [`crate::skybox::camera_far`] is what keeps them
/// in view at every draw distance.
pub const SKY_RADIUS: f32 = 4000.0;

pub const SUN_DISC_RADIUS: f32 = 120.0;

/// Edge length of the moon billboard at [`SKY_RADIUS`], sized to subtend retail's angle: the
/// `moon` generator's sprite quad measures 3.94 units and its init scale is 20 (dat-celestial-probe,
/// file 201), so retail's moon is 78.8 units across at the 900-unit celestial distance — 5.0°,
/// which is 350 units across at our 4000.
const MOON_DISC_EDGE: f32 = 350.0;

// The sun disc is authored HDR-overbright so it clears the bloom threshold with
// headroom; uncapped its ~22x peak blows the disc out to a solid white blob.
const SUN_DISC_MAX_INTENSITY: f32 = 8.0;

// moon.wesl's `params` is a vec4 for uniform alignment; only xyz carry meaning.
const MOON_PARAMS_PAD: f32 = 0.0;

const LIGHT_DISTANCE: f32 = 200.0;

// Margin under the `> 0.0` sun-up/moon-up tests so a SkyFxOverride-pinned body stays hidden.
const SKY_FX_BELOW_HORIZON_ALTITUDE: f32 = -0.25;

// Maps an F1 diffuse brightness k onto a DirectionalLight illuminance so the
// zone/actor fallback consumers' `k = illuminance / DIR_REF_LUX` recovers it (both
// use DIR_REF_LUX = 12000.0). Those Bevy lights stay capped at k = 1.0, because
// weather modifiers scale their illuminance and the fallbacks clamp at 1.0 anyway.
const DAT_DIR_REF_LUX: f32 = 12000.0;

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct VanaSky {
    pub hour: f32,

    pub moon_phase: f32,

    pub moon_illumination: f32,

    pub moon_waxing: bool,

    pub sun_altitude: f32,

    pub moon_altitude: f32,

    /// Unit vector toward the sun in Bevy axes. The moon is opposite. The light, the lens
    /// flare and the Sun/Moon-attached generators all read it, so they cannot disagree.
    pub sun_direction: Vec3,
}

impl VanaSky {
    /// Unit vector toward the moon in Bevy axes: opposite the sun at every phase, so the
    /// zone's tilt and fixed clock move it too
    /// (docs/sun-direction-observations-20261129.json, to_moon_ffxi).
    pub fn moon_direction(&self) -> Vec3 {
        -self.sun_direction
    }
}

pub fn vana_sky_from_clock(clock: &kuluu_render_core::vana_time::VanaClock) -> VanaSky {
    vana_sky_from_unix(clock.earth_unix_now())
}

/// The direction toward the sun in a zone without a tilt, in Bevy axes.
///
/// The reference turns the sun once per Vana'diel day: with theta = 2 pi x (hour / 24), the
/// FFXI-axis vector is (sin theta, cos theta, 0), so the sun rises at +X at 06:00 and is
/// overhead at 12:00 (docs/sun-direction-observations-20261129.json). Kuluu maps FFXI to
/// Bevy as (x, -y, -z).
pub fn sun_direction(hour: f32) -> Vec3 {
    tilted_sun_direction(hour, 0.0)
}

/// The direction toward the sun with the sun's circle rotated `tilt_deg` about the world X axis.
/// In FFXI axes the vector is (sin theta, cos theta cos phi, cos theta sin phi).
fn tilted_sun_direction(hour: f32, tilt_deg: f32) -> Vec3 {
    let theta = (hour / 24.0) * 2.0 * PI;
    let (sin_tilt, cos_tilt) = tilt_deg.to_radians().sin_cos();
    Vec3::new(
        theta.sin(),
        -theta.cos() * cos_tilt,
        -theta.cos() * sin_tilt,
    )
}

/// The zone effect routine that sets the zone's sun inputs.
const ZONE_INIT_ROUTINE: [u8; 4] = *b"@ini";
/// Effect-routine stage that fixes the sun and moon clock; its +8 dword is the time of day in
/// ticks.
const CLOCK_OVERRIDE_STAGE: u8 = 0xC0;
/// Effect-routine stage that tilts the sun's circle; its +8 word is signed whole degrees.
const TILT_STAGE: u8 = 0xC3;
/// Time-of-day ticks per Vana'diel hour (60 per Vana'diel second).
const CLOCK_TICKS_PER_HOUR: f32 = 216_000.0;

/// Per-zone inputs to the sun and moon positions.
///
/// The zone's `@ini` effect routine sets them, and a zone change resets them
/// (docs/sun-direction-observations-20261129.json, zone_inputs). The shipped data tilts
/// Reisenjima (zones 291 and 292) by 36 degrees and fixes the clock in Escha (288 and 289)
/// and Reisenjima Sanctorium (293).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct ZoneCelestial {
    /// Degrees the sun's circle turns about the world X axis.
    pub tilt_deg: f32,
    /// The Vana'diel hour the sun and moon use instead of the live clock.
    pub clock_override_hour: Option<f32>,
}

impl ZoneCelestial {
    /// Reads the clock and tilt stages of every `@ini` routine in a zone DAT.
    pub fn from_zone_dat(bytes: &[u8]) -> Self {
        fn walk(node: &ffxi_dat::chunk::ChunkNode<'_>, out: &mut ZoneCelestial) {
            for child in &node.children {
                let chunk = &child.chunk;
                if chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8
                    && chunk.name == ZONE_INIT_ROUTINE
                {
                    if let Ok(routine) =
                        ffxi_dat::scheduler::Scheduler::parse(chunk.name, chunk.data)
                    {
                        out.apply_stages(&routine);
                    }
                }
                walk(child, out);
            }
        }
        let mut out = Self::default();
        walk(&ffxi_dat::chunk::walk_tree(bytes), &mut out);
        out
    }

    fn apply_stages(&mut self, routine: &ffxi_dat::scheduler::Scheduler) {
        for timed in &routine.stages {
            let payload = timed.stage.id;
            match timed.stage.raw_type {
                CLOCK_OVERRIDE_STAGE => {
                    let ticks = u32::from_le_bytes(payload);
                    self.clock_override_hour = Some(ticks as f32 / CLOCK_TICKS_PER_HOUR);
                }
                TILT_STAGE => {
                    self.tilt_deg = f32::from(i16::from_le_bytes([payload[0], payload[1]]));
                }
                _ => {}
            }
        }
    }

    /// Places the sun and moon in `sky` for this zone. The live clock still drives `sky.hour`.
    pub fn place_bodies(&self, sky: &mut VanaSky) {
        let body_hour = self.clock_override_hour.unwrap_or(sky.hour);
        (sky.sun_altitude, sky.moon_altitude) = body_altitudes(body_hour);
        sky.sun_direction = tilted_sun_direction(body_hour, self.tilt_deg);
    }
}

// Whole Vana'diel days since the epoch — the index behind both the elemental weekday and the
// moon phase.
pub fn vana_day_index(clock: &kuluu_render_core::vana_time::VanaClock) -> u64 {
    let earth_since = (clock.earth_unix_now() - EARTH_EPOCH_UNIX as f64).max(0.0);
    (earth_since * 25.0 / 86400.0) as u64
}

// Set while the zone DAT's own Sun/Moon-attached particle generators are live, so the
// hand-authored disc primitives below stand down and retail's billboards are what the player
// sees. Written by celestial_particles (native only); stays false on wasm and in zones that
// ship no celestial set.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct DatCelestials {
    pub active: bool,
}

/// Selects the hand-authored sun and moon discs for skies without a DAT celestial set.
///
/// The reference draws no sun or moon where the active weather ships no Sun/Moon generators, so
/// the baseline omits this plugin. The DAT set still owns the sky whenever it is live; the discs
/// show only while [`DatCelestials`] is inactive.
pub struct ProceduralCelestialDiscsPlugin;

impl Plugin for ProceduralCelestialDiscsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProceduralCelestialDiscs>();
    }
}

/// Present when [`ProceduralCelestialDiscsPlugin`] is selected.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct ProceduralCelestialDiscs;

// Whether the active weather's celestial set (weat/<type>, with retail's suny fallback) carries
// a moon. Retail draws the moon only from that set, so a weather without one (Selbina's clod)
// shows no moon. None until a zone's set has been read, and indoors; the disc is then ungated.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct WeatherMoon(pub Option<bool>);

fn vana_sky_from_unix(earth_unix: f64) -> VanaSky {
    let earth_since = (earth_unix - EARTH_EPOCH_UNIX as f64).max(0.0);

    let vana_secs = earth_since * 25.0;
    let day_v_secs = 86400.0;
    let secs_into_day = vana_secs.rem_euclid(day_v_secs);
    let hour = (secs_into_day / 3600.0) as f32;

    let total_v_days = (vana_secs / day_v_secs).floor() as u64;
    let daysmod = (total_v_days + MOON_PHASE_OFFSET) % MOON_CYCLE_VANA_DAYS;
    let moon_phase = daysmod as f32 / MOON_CYCLE_VANA_DAYS as f32;

    let (moon_illumination, moon_waxing) = if daysmod < 42 {
        (1.0 - daysmod as f32 / 42.0, false)
    } else {
        ((daysmod as f32 - 42.0) / 42.0, true)
    };

    let (sun_altitude, moon_altitude) = body_altitudes(hour);

    VanaSky {
        hour,
        moon_phase,
        moon_illumination,
        moon_waxing,
        sun_altitude,
        moon_altitude,
        sun_direction: sun_direction(hour),
    }
}

/// The sun and moon altitudes, in radians, at a Vana'diel hour.
fn body_altitudes(hour: f32) -> (f32, f32) {
    let sun_altitude = if (6.0..=18.0).contains(&hour) {
        ((hour - 6.0) / 12.0 * PI).sin() * (PI / 2.0)
    } else {
        let night_hour = if hour < 6.0 { hour + 24.0 } else { hour };
        -((night_hour - 18.0) / 12.0 * PI).sin() * (PI / 2.0)
    };

    let moon_hour = (hour + 12.0) % 24.0;
    let moon_altitude = if (6.0..=18.0).contains(&moon_hour) {
        ((moon_hour - 6.0) / 12.0 * PI).sin() * (PI / 2.0)
    } else {
        -1.0
    };
    (sun_altitude, moon_altitude)
}

#[derive(Resource)]
pub struct CelestialMaterials {
    pub sun: Handle<StandardMaterial>,
    pub moon: Handle<crate::moon_material::MoonMaterial>,
}

#[derive(Default)]
pub struct MoonTransitionState {
    pub prev_sun_up: Option<bool>,
    pub prev_moon_up: Option<bool>,
    pub prev_phase_name: Option<&'static str>,
    pub prev_disc_shown: Option<bool>,
    // Perf: last-written celestial outputs. Unconditional per-frame writes to
    // DirectionalLight/Transform and Assets::get_mut fire change detection /
    // AssetEvent::Modified every frame; under vendored bevy 0.19's retained
    // render world that re-specializes and re-prepares bins (incl. every
    // shadow cascade view) each frame. Celestial motion is slow, so skip the
    // writes until the target moves beyond a small epsilon. Asset ids are
    // cached so a zone-reload material swap invalidates the cache.
    pub sun_light_written: Option<(Vec3, f32, Vec3, bool)>,
    pub moon_light_written: Option<(Vec3, f32, Vec3, bool)>,
    pub sun_disc_written: Option<(AssetId<StandardMaterial>, Vec3)>,
    pub moon_disc_written: Option<(
        AssetId<crate::moon_material::MoonMaterial>,
        Vec4,
        Vec4,
        Option<Vec4>,
    )>,
}

// ~half an 8-bit color step; light direction moves ~1.8e-3 rad/s of real time,
// so 1e-4 turns per-frame writes into a few writes per second.
const CELESTIAL_COLOR_EPS: f32 = 1.0 / 512.0;
const CELESTIAL_DIR_EPS: f32 = 1e-4;

fn celestial_scalar_changed(prev: f32, next: f32) -> bool {
    (prev - next).abs() > prev.abs().max(1.0) * 1e-3
}

pub fn spawn_sun_and_moon(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    moon_materials: &mut Assets<crate::moon_material::MoonMaterial>,
    settings: &kuluu_render_core::graphics_settings::GraphicsSettings,
) {
    use crate::graphics::settings::cascade_config_from_settings;
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        IsSun,
        DirectionalLight {
            illuminance: 0.0,
            shadow_maps_enabled: false,
            shadow_depth_bias: 0.2,

            shadow_normal_bias: 0.6,
            ..default()
        },
        cascade_config_from_settings(settings),
        bevy::light::VolumetricLight,
        Transform::from_xyz(0.0, LIGHT_DISTANCE, 0.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        IsMoon,
        DirectionalLight {
            illuminance: 0.0,

            shadow_maps_enabled: false,
            shadow_depth_bias: 0.2,
            shadow_normal_bias: 1.0,
            ..default()
        },
        cascade_config_from_settings(settings),
        bevy::light::VolumetricLight,
        Transform::from_xyz(0.0, -LIGHT_DISTANCE, 0.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let sphere = meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap());
    // Both celestial bodies ride SKY_RADIUS, far past every measured 0x2F fog distance,
    // and their DAT generators clear fog (measured sun0/sun1 and moon/kasa = 0x02C400C0;
    // research/XIClient CMoElem.cpp CMoElem::PrepDX). Bevy fogs unlit StandardMaterials too, so
    // without this the disc renders as a flat horizon-coloured blob.
    let sun_mat = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(20.0, 18.0, 10.0),
        unlit: true,
        fog_enabled: false,
        ..default()
    });

    let moon_quad = meshes.add(Rectangle::new(1.0, 1.0));
    let moon_mat = moon_materials.add(crate::moon_material::MoonMaterial::default());

    use bevy::light::{NotShadowCaster, NotShadowReceiver};
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        SunDisc,
        Mesh3d(sphere),
        MeshMaterial3d(sun_mat.clone()),
        Transform::from_scale(Vec3::splat(SUN_DISC_RADIUS)),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        MoonDisc,
        Mesh3d(moon_quad),
        MeshMaterial3d(moon_mat.clone()),
        Transform::from_scale(Vec3::splat(MOON_DISC_EDGE)),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
    ));

    commands.insert_resource(CelestialMaterials {
        sun: sun_mat,
        moon: moon_mat,
    });
}

pub fn sun_color_for_hour(hour: f32, sun_altitude: f32) -> (Color, f32) {
    if sun_altitude <= 0.0 {
        return (Color::BLACK, 0.0);
    }

    let elev = (sun_altitude / (PI / 2.0)).clamp(0.0, 1.0);

    let band = 3.0_f32;
    let dist_from_horizon = (hour - 6.0).min(18.0 - hour).max(0.0);
    let raw = ((band - dist_from_horizon) / band).clamp(0.0, 1.0);

    let warm = raw * raw * (3.0 - 2.0 * raw);

    let near_dusk = hour > 12.0;
    let (r, g, b) = if near_dusk {
        (1.0, 1.0 - 0.80 * warm, 1.0 - 0.95 * warm)
    } else {
        (1.0, 1.0 - 0.65 * warm, 1.0 - 0.85 * warm)
    };

    let lux = 1500.0 + 8500.0 * elev;
    (Color::srgb(r, g, b), lux)
}

/// Turn a celestial billboard's quad face toward the camera.
///
/// `Rectangle`'s only face is its +Z side (`bevy_mesh` dim2.rs: normals `[0,0,1]`, CCW from
/// +Z), and a `Material` impl has no cull-mode hook — `render/mesh.rs` pins `cull_mode:
/// Some(Face::Back)` for every one. `look_at(cam)` aims the quad's FORWARD (-Z) at the
/// camera, which shows it its back face and culls it away; the direction has to be the one
/// pointing away from the camera so +Z lands on the viewer.
fn face_camera(disc: &mut Transform, cam_pos: Vec3) {
    disc.look_to(disc.translation - cam_pos, Vec3::Y);
}

// DAT-space (FFXI, Y-down/Z-flipped) direction -> Bevy, same axis mapping as
// scene::mzb_to_bevy but for a direction (no translation).
fn ffxi_dir_to_bevy(d: [f32; 3]) -> Vec3 {
    Vec3::new(d[0], -d[1], -d[2])
}

// Split an F1 diffuse color [r,g,b,a] (as formed by ffxi_dat::weather::sample_weather)
// into a hue (max-normalized so color * k == the original diffuse) and a brightness k,
// matching how the zone/actor consumers reconstruct color * k. An untinted light can
// exceed 1.0, so k is not capped; the shaders saturate the lit colour instead.
fn diffuse_to_light(rgb: [f32; 3]) -> (Vec3, f32) {
    let v = Vec3::new(rgb[0], rgb[1], rgb[2]).max(Vec3::ZERO);
    let k = v.max_element();
    if k <= 1e-4 {
        (Vec3::ZERO, 0.0)
    } else {
        (v / k, k)
    }
}

/// The terrain(landscape) half of [`crate::weather::ZoneDirectionalLighting`]: retail's two
/// weather diffuse lights plus the ambient a block is drawn with.
#[derive(Clone, Copy)]
pub(crate) struct LandscapeLighting {
    pub(crate) sun_dir: Vec3,
    pub(crate) sun_color: Vec3,
    pub(crate) sun_k: f32,
    pub(crate) moon_dir: Vec3,
    pub(crate) moon_color: Vec3,
    pub(crate) moon_k: f32,
    pub(crate) ambient: Vec3,
}

// ZoneRenderer.cpp ZoneRenderer::RenderChunk2 draws each block through `positionedBlock->Area`:
// `GetWeatherDiffuseLights` (XiArea.cpp XiArea::GetWeatherDiffuseLights - env2 ColorPalette[0]/[1], the terrain
// block's sun/moon diffuse) and `GetAmbient(_, 0)` (XiArea.cpp XiArea::GetAmbient - env2
// ColorPalette[2]) are both read off that area, so the record fed here is the area's and
// not the zone's. Its OWN indoor flag decides how the moon slot is read: indoors the arc
// is replaced by one static diffuse and the moon bytes are a signed direction rather than
// a color (research/xim EnvironmentSection.kt getLightingParams).
//
// Outdoors, neither body is gated on the horizon and neither slot blends. The reference
// sets both terrain lights every frame from the sampled record and the raw sun and moon
// directions, so a set body still lights the faces turned toward it
// (docs/terrain-light-gating-implement-ad37-w79-20261217.json).
pub(crate) fn landscape_lighting(
    rec: &ffxi_dat::weather::WeatherRecord,
    sun_dir: Vec3,
    moon_dir: Vec3,
) -> LandscapeLighting {
    let ambient = Vec3::new(
        rec.ambient_landscape[0],
        rec.ambient_landscape[1],
        rec.ambient_landscape[2],
    );
    let (s_hue, s_k) = diffuse_to_light([
        rec.sunlight_diffuse_landscape[0],
        rec.sunlight_diffuse_landscape[1],
        rec.sunlight_diffuse_landscape[2],
    ]);

    let (m_hue, m_k) = diffuse_to_light([
        rec.moonlight_diffuse_landscape[0],
        rec.moonlight_diffuse_landscape[1],
        rec.moonlight_diffuse_landscape[2],
    ]);

    if rec.indoors {
        let land_dir = ffxi_dir_to_bevy(rec.indoor_light_dir_landscape);
        // The moon slot is free indoors, so it carries the zone's light where a record has one.
        let zone_dir = rec.zone_light_dir_landscape.map(ffxi_dir_to_bevy);
        let (moon_dir, moon_color, moon_k) = match zone_dir {
            Some(dir) if dir != Vec3::ZERO => (dir, m_hue, m_k),
            _ => (moon_dir, Vec3::ZERO, 0.0),
        };
        return LandscapeLighting {
            sun_dir: land_dir,
            sun_color: s_hue,
            sun_k: if land_dir == Vec3::ZERO { 0.0 } else { s_k },
            moon_dir,
            moon_color,
            moon_k,
            ambient,
        };
    }

    let (sun_dir, moon_dir) = if rec.overhead_light {
        (Vec3::Y, Vec3::Y)
    } else {
        (sun_dir, moon_dir)
    };
    LandscapeLighting {
        sun_dir,
        sun_color: s_hue,
        sun_k: s_k,
        moon_dir,
        moon_color: m_hue,
        moon_k: m_k,
        ambient,
    }
}

/// Real seconds between scene-light updates. The recorded direction swing takes nine
/// 0.1 blends between reads 0.31 s apart, so the light updates 30 times a second.
const SCENE_LIGHT_STEP_S: f32 = 1.0 / 30.0;
/// Share of the gap to the body's direction that the light closes each update.
const SCENE_LIGHT_DIRECTION_RATE: f32 = 0.1;
/// Share of the gap to the body's colour that the light closes each update.
const SCENE_LIGHT_FADE_IN_RATE: f32 = 0.1;
/// Share of the colour that the light loses each update while its colour is held at zero.
const SCENE_LIGHT_FADE_OUT_RATE: f32 = 0.3;
/// Cosine of the largest angle between the light and its body at which the body's colour shows.
/// Inferred from the dawn record: the sun colour began to rise between cosines 0.45 and 0.54.
/// The dusk moon colour is too dim to test it.
const SCENE_LIGHT_COLOUR_GATE_COS: f32 = 0.5;
/// A longer gap between frames snaps the light instead of replaying every update.
const SCENE_LIGHT_MAX_BACKLOG_S: f32 = 10.0;

/// Owns [`SceneLight`]. `sun_moon_system` advances it and the actor lighting reads it.
pub struct SceneLightPlugin;

impl Plugin for SceneLightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneLight>();
    }
}

/// The body that the scene light follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SceneLightBody {
    Sun,
    #[default]
    Moon,
}

/// The one directional light that lights actors outside, and its sun-to-moon swap.
///
/// The light follows the sun while the sun is at or above the horizon, and the moon
/// otherwise. Each update moves the direction 0.1 of the way to its body and renormalises.
/// The body's colour shows only while the light points within 60 degrees of the body.
/// Until then the colour fades to zero at 0.3 an update; after it, the colour rises at
/// 0.1 an update. So at each swap the colour goes out, the direction swings, and the new
/// colour comes up over about a second
/// (docs/lock-bundle-8nbt-paired-observations-w45-20261204.json g3-dawn-swap, g3-dusk-swap).
///
/// The colour is kept as weights of the area's sun and moon diffuse, so each area keeps its
/// own colours. The light snaps on its first update, on a zone change, and on request.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct SceneLight {
    /// Unit direction toward the light, in Bevy axes.
    pub direction: Vec3,
    pub sun_weight: f32,
    pub moon_weight: f32,
    body: SceneLightBody,
    backlog_s: f32,
    zone_file: Option<u32>,
    started: bool,
    /// Set to make the next update snap to the body, as a mode change outside normal play does.
    pub snap_requested: bool,
}

impl SceneLight {
    pub fn body(&self) -> SceneLightBody {
        self.body
    }

    /// Advances the light by `dt_s` real seconds toward the body that `sun_up` selects.
    pub fn advance(
        &mut self,
        dt_s: f32,
        sun_dir: Vec3,
        moon_dir: Vec3,
        sun_up: bool,
        zone_file: Option<u32>,
    ) {
        self.body = if sun_up {
            SceneLightBody::Sun
        } else {
            SceneLightBody::Moon
        };
        let target = match self.body {
            SceneLightBody::Sun => sun_dir,
            SceneLightBody::Moon => moon_dir,
        };
        self.backlog_s += dt_s.max(0.0);
        if !self.started
            || self.snap_requested
            || zone_file != self.zone_file
            || self.backlog_s > SCENE_LIGHT_MAX_BACKLOG_S
        {
            self.snap(target);
            self.zone_file = zone_file;
            return;
        }
        while self.backlog_s >= SCENE_LIGHT_STEP_S {
            self.backlog_s -= SCENE_LIGHT_STEP_S;
            self.step(target);
        }
    }

    fn snap(&mut self, target: Vec3) {
        self.direction = target.normalize_or_zero();
        (self.sun_weight, self.moon_weight) = self.body_weights(1.0);
        self.backlog_s = 0.0;
        self.started = true;
        self.snap_requested = false;
    }

    fn step(&mut self, target: Vec3) {
        let blended = self.direction.lerp(target, SCENE_LIGHT_DIRECTION_RATE);
        // Exact opposites cancel; the light then takes the body's direction.
        self.direction = blended.try_normalize().unwrap_or(target);
        let open = self.direction.dot(target) >= SCENE_LIGHT_COLOUR_GATE_COS;
        let (rate, goal) = if open {
            (SCENE_LIGHT_FADE_IN_RATE, 1.0)
        } else {
            (SCENE_LIGHT_FADE_OUT_RATE, 0.0)
        };
        let (sun_goal, moon_goal) = self.body_weights(goal);
        self.sun_weight += rate * (sun_goal - self.sun_weight);
        self.moon_weight += rate * (moon_goal - self.moon_weight);
    }

    fn body_weights(&self, weight: f32) -> (f32, f32) {
        match self.body {
            SceneLightBody::Sun => (weight, 0.0),
            SceneLightBody::Moon => (0.0, weight),
        }
    }

    /// The light's colour from one area's sun and moon diffuse.
    pub fn colour(&self, sun: Vec3, moon: Vec3) -> Vec3 {
        sun * self.sun_weight + moon * self.moon_weight
    }
}

/// The direction toward the light of the area an actor stands in. An indoor area holds a
/// fixed light from its weather record and ignores the time of day. An area without weather
/// takes its light from straight above. Every other area uses the zone's sun and moon model
/// light. A zero indoor direction means that the record gives no direction.
#[cfg(not(target_arch = "wasm32"))]
pub fn area_toward_light(record: &ffxi_dat::weather::WeatherRecord, model_direction: Vec3) -> Vec3 {
    if record.indoors {
        ffxi_dir_to_bevy(record.indoor_light_dir_entity)
    } else if record.overhead_light {
        Vec3::Y
    } else {
        model_direction
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn actor_area_lighting(
    record: &ffxi_dat::weather::WeatherRecord,
    scene_light: &SceneLight,
) -> (Vec4, Vec4, Vec4) {
    let ambient = Vec3::from_slice(&record.ambient_entity[..3]).extend(1.0);
    let sun = Vec3::from_slice(&record.sunlight_diffuse_entity[..3]);
    let moon = Vec3::from_slice(&record.moonlight_diffuse_entity[..3]);
    let direction = area_toward_light(record, scene_light.direction);
    let rgb = if record.indoors || record.overhead_light {
        sun
    } else {
        scene_light.colour(sun, moon)
    };
    (
        ambient,
        (-direction).normalize_or_zero().extend(0.0),
        rgb.extend(if direction == Vec3::ZERO { 0.0 } else { 1.0 }),
    )
}

pub fn moon_color_for_phase(illumination: f32, moon_altitude: f32) -> (Color, f32) {
    if moon_altitude <= 0.0 {
        return (Color::BLACK, 0.0);
    }
    let visibility = illumination.clamp(0.0, 1.0);
    let elev = (moon_altitude / (PI / 2.0)).clamp(0.0, 1.0);

    let lux = 1500.0 * visibility * (0.3 + 0.7 * elev);
    (Color::srgb(0.62, 0.72, 1.00), lux)
}

fn sun_transition_toast(sun_up: bool) -> kuluu_render_core::snapshot::ToastEvent {
    kuluu_render_core::snapshot::ToastEvent::debug(
        if sun_up { "☀ Sunrise" } else { "☀ Sunset" }.to_string(),
    )
}

fn moon_transition_toast(moon_up: bool) -> kuluu_render_core::snapshot::ToastEvent {
    kuluu_render_core::snapshot::ToastEvent::debug(
        if moon_up {
            "☾ Moonrise"
        } else {
            "☾ Moonset"
        }
        .to_string(),
    )
}

fn moon_phase_toast(
    phase: &str,
    illumination: f32,
    weekday: &str,
) -> kuluu_render_core::snapshot::ToastEvent {
    kuluu_render_core::snapshot::ToastEvent::debug(format!(
        "☾ Moon: {} ({:.0}% illuminated) — {}",
        phase,
        illumination * 100.0,
        weekday,
    ))
}

// Map our moon phase (0 = full, 0.5 = new; daysmod/84) to the retail 12-frame
// sprite index, where 0 = New and 6 = Full (research/xim EnvironmentManager.MoonPhase).
pub fn moon_phase_frame(moon_phase: f32) -> usize {
    const N: usize = ffxi_dat::sprite_sheet::MOON_PHASE_FRAMES;
    (((moon_phase - 0.5).rem_euclid(1.0) * N as f32).round() as usize) % N
}

// No-DAT fallback only. The authoritative tints are the parsed 0x4E DayOfWeekColor /
// 0x4F MoonPhaseColor generator opcodes (research/xim ParticleUpdaters.kt DayOfWeekColorUpdater),
// resolved by celestial_moon_tint below.
const WEEKDAY_MOON_TINT: [[f32; 3]; 8] = [
    [1.00, 0.82, 0.78],
    [1.00, 0.92, 0.78],
    [0.82, 0.92, 1.00],
    [0.85, 1.00, 0.88],
    [0.92, 0.98, 1.00],
    [0.95, 0.85, 1.00],
    [1.00, 1.00, 0.92],
    [0.78, 0.72, 0.85],
];

// research/xim Particle.kt: getColor() applies colorDayOfWeek then colorMoonPhase
// each via modulateInPlace(it, 2f) — a 2x modulate (out *= 2*c, clamped). Returns the
// combined moon tint in RGB. Falls back to WEEKDAY_MOON_TINT when the zone ships no
// 0x4E/0x4F tables (so the celestial look degrades to the hand-tuned constants).
fn celestial_moon_tint(
    tables: &crate::moon_material::CelestialColorTables,
    total_v_days: u64,
    moon_phase: f32,
) -> [f32; 3] {
    let mut rgb = WEEKDAY_MOON_TINT[(total_v_days % 8) as usize];
    let mut has_dat = false;
    if let Some(dow) = tables.day_of_week {
        let c = dow[(total_v_days % 8) as usize];
        rgb = [c[0], c[1], c[2]];
        has_dat = true;
    }
    if let Some(mp) = tables.moon_phase {
        let f = moon_phase_frame(moon_phase);
        let c = mp[f];
        let base = if has_dat { rgb } else { [1.0, 1.0, 1.0] };
        rgb = [
            (base[0] * 2.0 * c[0]).min(1.0),
            (base[1] * 2.0 * c[1]).min(1.0),
            (base[2] * 2.0 * c[2]).min(1.0),
        ];
    }
    rgb
}

// The hand-authored disc stands down when it is not selected, for the DAT billboards and for a
// weather set without a moon; an unread set leaves it to the sky alone.
fn moon_disc_shown(moon_visible: bool, discs_stand_down: bool, weather_moon: Option<bool>) -> bool {
    moon_visible && !discs_stand_down && weather_moon.unwrap_or(true)
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct SunMoonRenderCfg<'w> {
    pub settings: Res<'w, kuluu_render_core::graphics_settings::GraphicsSettings>,
    pub moon_sprite: Res<'w, crate::moon_material::MoonSpriteFrames>,
    pub color_tables: Res<'w, crate::moon_material::CelestialColorTables>,
    pub zone_weather: Res<'w, crate::weather::ZoneWeather>,
    pub zone_lighting: ResMut<'w, crate::weather::ZoneDirectionalLighting>,
    pub dat_celestials: Res<'w, DatCelestials>,
    pub procedural_discs: Option<Res<'w, ProceduralCelestialDiscs>>,
    pub weather_moon: Option<Res<'w, WeatherMoon>>,
    pub scene_light: ResMut<'w, SceneLight>,
    pub time: Res<'w, Time>,
}

/// The AnimationTest box's night-fx kill switches (panel checkboxes in
/// `kuluu::view_native::animation_test_scene`). Forcing an altitude below the horizon drives the
/// light, disc and published zone dir-lighting scalars down their existing "below the horizon"
/// path. The lens flare has no altitude test, so it reads the sun and moon switches itself. Only
/// the box inserts it; without the resource (a real session) everything stays authored.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct SkyFxOverride {
    /// Sun pinned below the horizon: sun light, disc and landscape dir0 term off.
    pub sun: bool,
    /// Moon pinned below the horizon: moon light, disc and landscape dir1 term off.
    pub moon: bool,
    /// Star dome hidden whatever the sky says (the dome's own fade reads raw altitudes).
    pub stars: bool,
    /// Camera distance fog suppressed (`atmosphere::suppress_distance_fog_when_overridden`).
    pub fog: bool,
}

/// Keeps the sun and moon shadow maps off while nothing selected draws into them. Runs after
/// [`sun_moon_system`], which turns them on for every lit body outdoors.
pub fn gate_sun_moon_shadow_maps(
    settings: Option<Res<kuluu_render_core::graphics_settings::GraphicsSettings>>,
    owners: Option<Res<kuluu_render_core::graphics_settings::EnhancedGraphicsOwners>>,
    weather: Option<Res<crate::weather::ZoneWeather>>,
    mut lights: Query<&mut DirectionalLight, Or<(With<IsSun>, With<IsMoon>)>>,
) {
    let Some(settings) = settings else {
        return;
    };
    let wanted =
        kuluu_render_core::graphics_settings::EnhancedGraphicsOwners::of(owners.as_deref())
            .sun_maps_wanted(&settings);
    let indoors = weather.is_some_and(|w| w.current.is_some_and(|rec| rec.indoors));
    for mut light in &mut lights {
        let draws = wanted && !indoors && light.illuminance > 0.0;
        if light.shadow_maps_enabled != draws {
            light.shadow_maps_enabled = draws;
        }
    }
}

/// The sun's depth map self-shadows, so it tracks the illuminating light;
/// retail's ground-projected shadow direction is not an occlusion ray.
pub fn sun_moon_system(
    mut sky: ResMut<VanaSky>,
    mut q_sun: Query<
        (&mut DirectionalLight, &mut Transform),
        (
            With<IsSun>,
            Without<IsMoon>,
            Without<SunDisc>,
            Without<MoonDisc>,
            Without<crate::weather::ZoneViewCamera>,
        ),
    >,
    mut q_moon: Query<
        (&mut DirectionalLight, &mut Transform),
        (
            With<IsMoon>,
            Without<IsSun>,
            Without<SunDisc>,
            Without<MoonDisc>,
            Without<crate::weather::ZoneViewCamera>,
        ),
    >,
    mut q_sun_disc: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        (
            With<SunDisc>,
            Without<MoonDisc>,
            Without<IsSun>,
            Without<IsMoon>,
            Without<crate::weather::ZoneViewCamera>,
        ),
    >,
    mut q_moon_disc: Query<
        (&mut Transform, &mut Visibility),
        (
            With<MoonDisc>,
            Without<SunDisc>,
            Without<IsSun>,
            Without<IsMoon>,
            Without<crate::weather::ZoneViewCamera>,
        ),
    >,
    q_cam: Query<&Transform, With<crate::weather::ZoneViewCamera>>,
    materials_handle: Option<Res<CelestialMaterials>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut moon_materials: ResMut<Assets<crate::moon_material::MoonMaterial>>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    zone_celestial: Option<Res<ZoneCelestial>>,
    sky_fx: Option<Res<SkyFxOverride>>,
    mut render_cfg: SunMoonRenderCfg,
    mut transition_state: Local<MoonTransitionState>,
) {
    let MoonTransitionState {
        prev_sun_up,
        prev_moon_up,
        prev_phase_name,
        prev_disc_shown,
        sun_light_written,
        moon_light_written,
        sun_disc_written,
        moon_disc_written,
    } = &mut *transition_state;
    *sky = vana_sky_from_clock(&vana_clock);
    if let Some(zone_celestial) = zone_celestial {
        zone_celestial.place_bodies(&mut sky);
    }
    // Box override: pin the sun under the horizon before any consumer reads it (the moon gets its
    // own clamp where its altitude is recomputed below).
    if sky_fx.as_ref().is_some_and(|ov| ov.sun) {
        sky.sun_altitude = sky.sun_altitude.min(SKY_FX_BELOW_HORIZON_ALTITUDE);
    }

    let sun_up_now = sky.sun_altitude > 0.0;
    if let Some(prev) = *prev_sun_up {
        if prev != sun_up_now {
            toasts.write(sun_transition_toast(sun_up_now));
        }
    }
    *prev_sun_up = Some(sun_up_now);

    let moon_up_now = sky.moon_altitude > 0.0;
    if let Some(prev) = *prev_moon_up {
        if prev != moon_up_now {
            toasts.write(moon_transition_toast(moon_up_now));
        }
    }
    *prev_moon_up = Some(moon_up_now);

    let phase_name = moon_phase_name((sky.moon_phase * MOON_CYCLE_VANA_DAYS as f32).round() as u64);
    if let Some(prev) = *prev_phase_name {
        if prev != phase_name {
            let weekday = kuluu_render_core::vana_time::VanaWeekday::from_vana_day(vana_day_index(
                &vana_clock,
            ))
            .name();
            toasts.write(moon_phase_toast(phase_name, sky.moon_illumination, weekday));
        }
    }
    *prev_phase_name = Some(phase_name);

    let sun_dir = sky.sun_direction;

    // research/xim EnvironmentSection.kt: the 0x2F terrain block's sun/moon
    // diffuse colors are authoritative when the zone ships records; the synthetic
    // sun_color_for_hour/moon_color_for_phase path is the records.is_empty() fallback.
    let dat = render_cfg.zone_weather.current;

    let indoors = dat.is_some_and(|rec| rec.indoors);

    // research/xim EnvironmentSection.kt getLightingParams: indoors, the sun/moon arc is
    // replaced by ONE static diffuse light (direction from the moon-color bytes,
    // color from the sun diffuse) and cascade shadow-mapping has no retail
    // equivalent inside — the sun must not reach through walls.
    //
    // These two Bevy DirectionalLights stay on the ZONE record even though the
    // published terrain lighting below follows the player's area: they drive the
    // shadow cascade (a zone-wide directional whose retail counterpart is not the
    // per-block palette at all) and the no-record fallback in
    // ffxi_zone_material::update_zone_material_lighting, which the FFXI materials
    // reach only when the zone ships no 0x2F records — and then there is no area
    // record either.
    let (sun_color, sun_lux, sun_to_dir) = match dat {
        Some(rec) if rec.indoors => {
            let d = rec.sunlight_diffuse_entity;
            let (hue, k) = diffuse_to_light([d[0], d[1], d[2]]);
            let dir = ffxi_dir_to_bevy(rec.indoor_light_dir_entity);
            if dir == Vec3::ZERO || k <= 0.0 {
                (Color::BLACK, 0.0, sun_dir)
            } else {
                (
                    Color::linear_rgb(hue.x, hue.y, hue.z),
                    k.min(1.0) * DAT_DIR_REF_LUX,
                    dir,
                )
            }
        }
        Some(rec) if rec.overhead_light || sky.sun_altitude > 0.0 => {
            let d = rec.sunlight_diffuse_landscape;
            let (hue, k) = diffuse_to_light([d[0], d[1], d[2]]);
            (
                Color::linear_rgb(hue.x, hue.y, hue.z),
                k.min(1.0) * DAT_DIR_REF_LUX,
                if rec.overhead_light { Vec3::Y } else { sun_dir },
            )
        }
        Some(_) => (Color::BLACK, 0.0, sun_dir),
        None => {
            let (c, lux) = sun_color_for_hour(sky.hour, sky.sun_altitude);
            (c, lux, sun_dir)
        }
    };

    // iter_mut over single_mut throughout: the InGame OnExit bulk-despawn can race
    // setup_world and leave duplicate/orphaned sun/moon entities; single_mut() then
    // returns Err and silently stops updating light, position and visibility.
    let sun_rgb_lin = {
        let c = sun_color.to_linear();
        Vec3::new(c.red, c.green, c.blue)
    };
    if sun_light_written.is_none_or(|(rgb, lux, dir, prev_indoors)| {
        rgb.distance(sun_rgb_lin) > CELESTIAL_COLOR_EPS
            || celestial_scalar_changed(lux, sun_lux)
            || dir.distance(sun_to_dir) > CELESTIAL_DIR_EPS
            || prev_indoors != indoors
    }) {
        for (mut light, mut xf) in q_sun.iter_mut() {
            light.color = sun_color;
            light.illuminance = sun_lux;
            light.shadow_maps_enabled = !indoors && sun_lux > 0.0;
            *xf = Transform::from_translation(sun_to_dir * LIGHT_DISTANCE)
                .looking_at(Vec3::ZERO, Vec3::Y);
        }
        *sun_light_written = Some((sun_rgb_lin, sun_lux, sun_to_dir, indoors));
    }

    let moon_dir = sky.moon_direction();

    let moon_altitude = moon_dir.y.asin();
    sky.moon_altitude = moon_altitude;
    if sky_fx.as_ref().is_some_and(|ov| ov.moon) {
        sky.moon_altitude = sky.moon_altitude.min(SKY_FX_BELOW_HORIZON_ALTITUDE);
    }
    let moon_pos = moon_dir * LIGHT_DISTANCE;
    let (moon_color, moon_lux) = match dat {
        Some(rec) if indoors || rec.overhead_light => (Color::BLACK, 0.0),
        Some(rec) if sky.moon_altitude > 0.0 => {
            let d = rec.moonlight_diffuse_landscape;
            let (hue, k) = diffuse_to_light([d[0], d[1], d[2]]);
            (
                Color::linear_rgb(hue.x, hue.y, hue.z),
                k.min(1.0) * DAT_DIR_REF_LUX,
            )
        }
        Some(_) => (Color::BLACK, 0.0),
        None => moon_color_for_phase(sky.moon_illumination, sky.moon_altitude),
    };
    let moon_rgb_lin = {
        let c = moon_color.to_linear();
        Vec3::new(c.red, c.green, c.blue)
    };
    if moon_light_written.is_none_or(|(rgb, lux, dir, prev_indoors)| {
        rgb.distance(moon_rgb_lin) > CELESTIAL_COLOR_EPS
            || celestial_scalar_changed(lux, moon_lux)
            || dir.distance(moon_dir) > CELESTIAL_DIR_EPS
            || prev_indoors != indoors
    }) {
        for (mut light, mut xf) in q_moon.iter_mut() {
            light.color = moon_color;
            light.illuminance = moon_lux;
            light.shadow_maps_enabled = !indoors && moon_lux > 0.0;
            *xf = Transform::from_translation(moon_pos).looking_at(Vec3::ZERO, Vec3::Y);
        }
        *moon_light_written = Some((moon_rgb_lin, moon_lux, moon_dir, indoors));
    }

    // Publish the entity(model) + landscape(terrain) split for the actor- and
    // zone-material lighting consumers. The model light is the one SceneLight;
    // landscape feeds both sun(dir0) and moon(dir1) slots from the terrain block.
    render_cfg.scene_light.advance(
        render_cfg.time.delta_secs(),
        sun_dir,
        moon_dir,
        sky.sun_altitude >= 0.0,
        render_cfg.zone_weather.file_id,
    );
    let scene_light = *render_cfg.scene_light;
    let zone_land = dat.map(|rec| landscape_lighting(&rec, sun_dir, moon_dir));
    let land = zone_land;
    let zone_sun_k = zone_land.map_or(0.0, |z| z.sun_k);

    if let Some((rec, land)) = dat.zip(land).filter(|(r, _)| r.indoors) {
        // research/xim EnvironmentSection.kt getLightingParams: the model block collapses to one
        // static indoor diffuse — direction from the block's moon-color bytes, color
        // from its sun diffuse, no time gating.
        let model_dir = ffxi_dir_to_bevy(rec.indoor_light_dir_entity);
        let model_rgb = Vec3::new(
            rec.sunlight_diffuse_entity[0],
            rec.sunlight_diffuse_entity[1],
            rec.sunlight_diffuse_entity[2],
        )
        .max(Vec3::ZERO);
        let model_k = model_rgb.x.max(model_rgb.y).max(model_rgb.z).max(0.0);
        let model_color = if model_k > 1e-4 {
            model_rgb / model_k
        } else {
            Vec3::ZERO
        };

        *render_cfg.zone_lighting = crate::weather::ZoneDirectionalLighting {
            valid: true,
            indoors: true,
            model_dir,
            model_color,
            model_k: if model_dir == Vec3::ZERO {
                0.0
            } else {
                model_k
            },
            ambient_entity: Vec3::new(
                rec.ambient_entity[0],
                rec.ambient_entity[1],
                rec.ambient_entity[2],
            ),
            sun_dir: land.sun_dir,
            sun_color: land.sun_color,
            sun_k: land.sun_k,
            moon_dir: land.moon_dir,
            moon_color: land.moon_color,
            moon_k: land.moon_k,
            ambient_landscape: land.ambient,
            zone_sun_k,
            sky_sun_dir: sun_dir,
            sky_moon_dir: moon_dir,
            environment_light: Some(Vec3::from_array(rec.environment_light.term(rec.indoors))),
        };
    } else if let Some((rec, land)) = dat.zip(land) {
        let (e_sun_hue, e_sun_k) = diffuse_to_light([
            rec.sunlight_diffuse_entity[0],
            rec.sunlight_diffuse_entity[1],
            rec.sunlight_diffuse_entity[2],
        ]);
        let (e_moon_hue, e_moon_k) = diffuse_to_light([
            rec.moonlight_diffuse_entity[0],
            rec.moonlight_diffuse_entity[1],
            rec.moonlight_diffuse_entity[2],
        ]);
        let (model_dir, model_rgb) = if rec.overhead_light {
            (Vec3::Y, e_sun_hue * e_sun_k)
        } else {
            (
                scene_light.direction,
                scene_light.colour(e_sun_hue * e_sun_k, e_moon_hue * e_moon_k),
            )
        };
        // model_k can exceed 1.0 when the sampled sun or moon is untinted and overbright;
        // the actor shader saturates the lit vertex colour. Scalar max for the cranelift
        // dev backend, which can't lower glam's horizontal-max intrinsic.
        let model_k = model_rgb.x.max(model_rgb.y).max(model_rgb.z).max(0.0);
        let model_color = if model_k > 1e-4 {
            model_rgb / model_k
        } else {
            Vec3::ZERO
        };

        *render_cfg.zone_lighting = crate::weather::ZoneDirectionalLighting {
            valid: true,
            indoors: rec.indoors,
            model_dir,
            model_color,
            model_k,
            ambient_entity: Vec3::new(
                rec.ambient_entity[0],
                rec.ambient_entity[1],
                rec.ambient_entity[2],
            ),
            sun_dir: land.sun_dir,
            sun_color: land.sun_color,
            sun_k: land.sun_k,
            moon_dir: land.moon_dir,
            moon_color: land.moon_color,
            moon_k: land.moon_k,
            ambient_landscape: land.ambient,
            zone_sun_k,
            sky_sun_dir: sun_dir,
            sky_moon_dir: moon_dir,
            environment_light: Some(Vec3::from_array(rec.environment_light.term(rec.indoors))),
        };
    } else {
        render_cfg.zone_lighting.valid = false;
        render_cfg.zone_lighting.environment_light = None;
    }

    let cam_pos = q_cam.single().map(|t| t.translation).unwrap_or(Vec3::ZERO);

    // The zone DAT's own Sun/Moon billboards are retail's celestial bodies; where they run,
    // these hand-authored primitives would draw a second sun and moon on top of them.
    let discs_stand_down =
        render_cfg.dat_celestials.active || render_cfg.procedural_discs.is_none();
    let sun_visible = sky.sun_altitude > -0.05 && !discs_stand_down;
    // No shipped zone DAT carries a sun sprite sheet (surveyed over all 298 resolvable zone
    // DATs, kuluu-nykm): retail's sun art is the Sun-attached StaticMesh generators sun0/sun1
    // (mesh `suns`/`sun2`, pinned by ffxi-dat particle_gen::tests
    // ::real_dat_sun_is_a_sun_attached_static_mesh_not_a_sprite_sheet) plus the lf0x
    // screen-space flare chain, so this disc is always the procedural sphere.
    for (mut disc, mut vis, _) in q_sun_disc.iter_mut() {
        disc.translation = cam_pos + sun_dir * SKY_RADIUS;
        disc.scale = Vec3::splat(SUN_DISC_RADIUS);
        *vis = if sun_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    let moon_visible = sky.moon_altitude > 0.0 && sky.moon_illumination > 0.02;
    let disc_shown = moon_disc_shown(
        moon_visible,
        discs_stand_down,
        render_cfg.weather_moon.as_ref().and_then(|m| m.0),
    );
    let moon_world = cam_pos + moon_dir * SKY_RADIUS;
    let disc_count = q_moon_disc.iter().count();
    for (mut disc, mut vis) in q_moon_disc.iter_mut() {
        disc.translation = moon_world;
        disc.scale = Vec3::splat(MOON_DISC_EDGE);
        face_camera(&mut disc, cam_pos);
        *vis = if disc_shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if *prev_disc_shown != Some(disc_shown) {
        info!(
            hour = sky.hour,
            moon_altitude = sky.moon_altitude,
            moon_illumination = sky.moon_illumination,
            disc_y = moon_world.y - cam_pos.y,
            sprite_loaded = render_cfg.moon_sprite.0.is_some(),
            shown = disc_shown,
            disc_count,
            "moon disc visibility"
        );
        *prev_disc_shown = Some(disc_shown);
    }

    // Perf A/B diagnostic: unconditional per-frame get_mut() on these two
    // StandardMaterials fires AssetEvent::Modified every frame (std churn in
    // the perf HUD). Set FFXI_FREEZE_CELESTIAL_MAT=1 to skip the writes.
    let freeze_celestial_mat = std::env::var_os("FFXI_FREEZE_CELESTIAL_MAT").is_some();

    if let Some(handles) = materials_handle
        .as_deref()
        .filter(|_| !freeze_celestial_mat)
    {
        {
            let visible = sky.sun_altitude.max(-0.2);

            let elev_norm = (visible / (PI / 2.0)).clamp(0.0, 1.0);
            let intensity = if visible > 0.0 {
                8.0 + 14.0 * elev_norm
            } else {
                (1.0 + 5.0 * (visible + 0.2) / 0.2).max(0.0)
            }
            .min(SUN_DISC_MAX_INTENSITY);
            let c = sun_color.to_linear();
            let rgb = Vec3::new(
                c.red * intensity,
                c.green * intensity * 0.95,
                c.blue * intensity * 0.75,
            );
            let id = handles.sun.id();
            if sun_disc_written.is_none_or(|(prev_id, prev_rgb)| {
                prev_id != id
                    || prev_rgb.distance(rgb) > CELESTIAL_COLOR_EPS * rgb.length().max(1.0)
            }) {
                if let Some(mut sun_mat) = materials.get_mut(&handles.sun) {
                    sun_mat.base_color = Color::linear_rgb(rgb.x, rgb.y, rgb.z);
                    *sun_disc_written = Some((id, rgb));
                }
            }
        }
        {
            let visibility = sky.moon_illumination.clamp(0.0, 1.0);

            let intensity = if sky.moon_altitude > 0.0 {
                0.6 + 1.4 * visibility
            } else {
                0.0
            };

            let total_v_days = vana_day_index(&vana_clock);
            let tint = celestial_moon_tint(&render_cfg.color_tables, total_v_days, sky.moon_phase);

            let frame_uv = render_cfg
                .moon_sprite
                .0
                .map(|frames| frames[moon_phase_frame(sky.moon_phase)]);
            let mode = if frame_uv.is_some() { 2.0 } else { 0.0 };
            let tint_v = Vec4::new(tint[0], tint[1], tint[2], mode);
            let params_v = Vec4::new(
                sky.moon_illumination,
                if sky.moon_waxing { 1.0 } else { -1.0 },
                intensity,
                MOON_PARAMS_PAD,
            );
            let id = handles.moon.id();
            if moon_disc_written.is_none_or(|(prev_id, prev_tint, prev_params, prev_frame)| {
                prev_id != id
                    || prev_tint.distance(tint_v) > CELESTIAL_COLOR_EPS
                    || prev_params.distance(params_v) > 1e-3
                    || prev_frame != frame_uv
            }) {
                if let Some(mut moon_mat) = moon_materials.get_mut(&handles.moon) {
                    if let Some(f) = frame_uv {
                        moon_mat.data.frame_uv = f;
                    }
                    moon_mat.data.tint = tint_v;
                    moon_mat.data.params = params_v;
                    *moon_disc_written = Some((id, tint_v, params_v, frame_uv));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ffxi_dat::weather::WeatherRecord;

    use super::*;
    use kuluu_render_core::vana_time::EARTH_SECS_PER_VANA_DAY;

    // Reference draw log, Selbina, October build: world directions (FFXI axes, Y down) of the
    // sun1 billboard at each requested hour. Every capture landed 15.2 Vana minutes late.
    #[test]
    fn the_sun_and_moon_follow_the_reference_path() {
        const CAPTURE_LAG_HOURS: f32 = 15.2 / 60.0;
        let samples: [(f32, [f32; 3]); 6] = [
            (6.0, [0.998, -0.065, 0.0]),
            (9.0, [0.659, -0.752, 0.0]),
            (12.0, [-0.066, -0.998, 0.0]),
            (15.0, [-0.752, -0.659, 0.0]),
            (21.0, [-0.659, 0.752, 0.0]),
            (3.0, [0.753, 0.658, 0.0]),
        ];
        for (hour, [x, y, z]) in samples {
            let reference = Vec3::new(x, -y, -z).normalize();
            let sun = sun_direction(hour + CAPTURE_LAG_HOURS);
            assert!(
                sun.angle_between(reference).to_degrees() < 0.5,
                "{hour}h: {sun} vs {reference}"
            );
        }
    }

    #[test]
    fn celestial_transition_toasts_are_devhud_only() {
        let toasts = [
            (sun_transition_toast(true), "☀ Sunrise"),
            (sun_transition_toast(false), "☀ Sunset"),
            (moon_transition_toast(true), "☾ Moonrise"),
            (moon_transition_toast(false), "☾ Moonset"),
            (
                moon_phase_toast("Full Moon", 1.0, "Firesday"),
                "☾ Moon: Full Moon (100% illuminated) — Firesday",
            ),
        ];
        for (toast, want_text) in toasts {
            assert_eq!(toast.line.text, want_text);
            assert!(
                !kuluu_render_core::snapshot::chat_line_visible(toast.line.channel, false),
                "{want_text} must stay out of player chat"
            );
            assert!(kuluu_render_core::snapshot::chat_line_visible(
                toast.line.channel,
                true
            ));
        }
    }

    // A light that has followed `body` for a while, so the next update does not snap.
    fn settled_light(body: SceneLightBody, direction: Vec3, weight: f32) -> SceneLight {
        let mut light = SceneLight {
            direction,
            body,
            started: true,
            zone_file: Some(SELBINA_WEATHER_FILE),
            ..SceneLight::default()
        };
        (light.sun_weight, light.moon_weight) = light.body_weights(weight);
        light
    }

    const SELBINA_WEATHER_FILE: u32 = 248;
    const UPDATES_PER_READ: f32 = 9.0;

    fn advance_updates(light: &mut SceneLight, updates: f32, sun: Vec3, moon: Vec3, sun_up: bool) {
        light.advance(
            updates * SCENE_LIGHT_STEP_S + 1e-4,
            sun,
            moon,
            sun_up,
            Some(SELBINA_WEATHER_FILE),
        );
    }

    // Reference record, Selbina 06:00 (docs/lock-bundle-8nbt-paired-observations-w45-20261204.json
    // g3-dawn-swap): reads 0.31 s apart from 23.54 s, colour 0 then rising toward 0.6745.
    #[test]
    fn the_dawn_swing_and_colour_rise_follow_the_reference_record() {
        const SUN_RED: f32 = 0.6745;
        let sun = Vec3::new(-0.99995, 0.0096, 0.0).normalize();
        let moon = -sun;
        let mut light = settled_light(SceneLightBody::Sun, Vec3::new(0.070604, 0.997504, 0.0), 0.0);
        light.sun_weight = 0.0;
        let reads = [
            ([-0.719944, 0.694032], 0.231964),
            ([-0.951961, 0.306219], 0.503058),
            ([-0.992222, 0.124477], 0.608086),
            ([-0.998639, 0.052157], 0.648776),
        ];
        for ([x, y], red) in reads {
            advance_updates(&mut light, UPDATES_PER_READ, sun, moon, true);
            let want = Vec3::new(x, y, 0.0);
            assert!(
                light.direction.angle_between(want).to_degrees() < 3.0,
                "{} vs {want}",
                light.direction
            );
            let got = light.colour(Vec3::splat(SUN_RED), Vec3::ZERO).x;
            assert!((got - red).abs() < 0.05, "colour {got} vs {red}");
        }
    }

    // Reference record, Selbina 18:00 (g3-dusk-swap): the sun colour is gone before the
    // direction swings, and the moon direction is reached about 3.3 s after the swap.
    #[test]
    fn at_dusk_the_colour_goes_out_before_the_light_swings() {
        let sun = Vec3::new(0.9999, 0.001, 0.0).normalize();
        let moon = Vec3::new(-0.9999, 0.001, 0.0).normalize();
        let mut light = settled_light(SceneLightBody::Sun, sun, 1.0);
        const FADE_UPDATES: f32 = 18.0;
        advance_updates(&mut light, FADE_UPDATES, sun, moon, false);
        assert!(light.sun_weight < 0.01, "{}", light.sun_weight);
        assert!(light.direction.angle_between(sun).to_degrees() < 5.0);

        const SWING_UPDATES: f32 = 82.0;
        advance_updates(&mut light, SWING_UPDATES, sun, moon, false);
        assert!(light.direction.angle_between(moon).to_degrees() < 5.0);
        assert_eq!(light.body(), SceneLightBody::Moon);
    }

    // The reference actor shading shows no step at 18:00. A face toward the moon, unlit by the
    // setting sun, must stay unlit while the light swings over it.
    #[test]
    fn a_face_turned_from_the_setting_sun_is_not_lit_during_the_swing() {
        let sun = Vec3::new(0.9999, 0.007, 0.0).normalize();
        let moon = -sun + Vec3::new(0.0, 0.014, 0.0);
        let face = moon.normalize();
        let sun_colour = Vec3::new(0.745, 0.557, 0.337);
        let mut light = settled_light(SceneLightBody::Sun, sun, 1.0);
        const SWAP_UPDATES: u32 = 150;
        for _ in 0..SWAP_UPDATES {
            advance_updates(&mut light, 1.0, sun, moon.normalize(), false);
            let lit = light.colour(sun_colour, Vec3::ZERO).x * face.dot(light.direction).max(0.0);
            assert!(lit < 0.02, "lit {lit} at {}", light.direction);
        }
    }

    #[test]
    fn the_scene_light_snaps_on_its_first_update_and_on_a_zone_change() {
        let sun = Vec3::new(-1.0, 0.2, 0.0).normalize();
        let moon = -sun;
        let mut light = SceneLight::default();
        light.advance(
            SCENE_LIGHT_STEP_S,
            sun,
            moon,
            true,
            Some(SELBINA_WEATHER_FILE),
        );
        assert_eq!(light.direction, sun);
        assert_eq!((light.sun_weight, light.moon_weight), (1.0, 0.0));

        light.advance(
            SCENE_LIGHT_STEP_S,
            sun,
            moon,
            false,
            Some(SELBINA_WEATHER_FILE + 1),
        );
        assert_eq!(light.direction, moon);
        assert_eq!((light.sun_weight, light.moon_weight), (0.0, 1.0));

        light.snap_requested = true;
        light.advance(
            SCENE_LIGHT_STEP_S,
            sun,
            moon,
            true,
            Some(SELBINA_WEATHER_FILE + 1),
        );
        assert_eq!(light.direction, sun);
        assert!(!light.snap_requested);
    }

    // The celestial discs are single-sided `Rectangle` quads under an unconditional
    // `cull_mode: Some(Face::Back)`, so an orientation that lands the quad's -Z on the viewer
    // draws nothing at all. Assert the face normal, not just "some rotation happened".
    #[test]
    fn a_billboard_shows_its_textured_face_to_the_camera() {
        let cam = Vec3::new(120.0, 30.0, -45.0);
        for dir in [Vec3::Y, Vec3::X, Vec3::NEG_Z, Vec3::new(0.6, 0.7, -0.4)] {
            let mut disc = Transform::from_translation(cam + dir.normalize() * SKY_RADIUS);
            face_camera(&mut disc, cam);
            let to_cam = (cam - disc.translation).normalize();
            let quad_normal = disc.rotation * Vec3::Z;
            assert!(
                quad_normal.dot(to_cam) > 0.999,
                "quad normal {quad_normal} faces away from the camera ({to_cam})"
            );
        }
    }

    // The outdoor terrain lights are horizon-gated, so every test that asserts on
    // them anchors the clock instead of letting `VanaClock::default()` read the
    // wall clock.
    const NOON_VANA_HOUR: f32 = 12.0;

    #[test]
    fn a_weather_set_without_a_moon_hides_the_disc() {
        assert!(moon_disc_shown(true, false, Some(true)));
        assert!(moon_disc_shown(true, false, None));
        assert!(!moon_disc_shown(true, false, Some(false)));
        assert!(!moon_disc_shown(false, false, Some(true)));
        assert!(!moon_disc_shown(true, true, Some(true)));
    }

    // The baseline draws no hand-authored sun without the fallback selection, and the selection
    // still yields to a live DAT set.
    #[test]
    fn the_sun_disc_shows_only_when_selected_and_the_dat_set_is_inactive() {
        for (selected, dat_active, shown) in [
            (false, false, false),
            (false, true, false),
            (true, false, true),
            (true, true, false),
        ] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default()))
                .init_asset::<StandardMaterial>()
                .init_asset::<crate::moon_material::MoonMaterial>()
                .add_message::<kuluu_render_core::snapshot::ToastEvent>()
                .init_resource::<VanaSky>()
                .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
                .init_resource::<crate::moon_material::MoonSpriteFrames>()
                .init_resource::<crate::moon_material::CelestialColorTables>()
                .init_resource::<crate::weather::ZoneWeather>()
                .init_resource::<crate::weather::ZoneDirectionalLighting>()
                .init_resource::<SceneLight>()
                .insert_resource(DatCelestials { active: dat_active })
                .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                    NOON_VANA_HOUR,
                ))
                .add_systems(Update, sun_moon_system);
            if selected {
                app.add_plugins(ProceduralCelestialDiscsPlugin);
            }
            let disc = app
                .world_mut()
                .spawn((
                    SunDisc,
                    MeshMaterial3d::<StandardMaterial>(Handle::default()),
                    Visibility::Hidden,
                    Transform::default(),
                ))
                .id();
            app.update();
            let vis = *app.world().get::<Visibility>(disc).unwrap();
            assert_eq!(
                vis == Visibility::Inherited,
                shown,
                "selected {selected}, DAT set active {dat_active}"
            );
        }
    }

    #[test]
    fn celestial_shadow_maps_follow_the_active_light_through_day_night_and_indoors() {
        const MORNING_HOUR: f32 = 7.0;
        const NIGHT_HOUR: f32 = 2.0;
        const DIFFUSE: [f32; 4] = [0.6, 0.6, 0.6, 1.0];
        const AMBIENT: [f32; 4] = [0.2, 0.2, 0.2, 1.0];
        const DIRECTION_EPSILON: f32 = 1e-4;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<StandardMaterial>()
            .init_asset::<crate::moon_material::MoonMaterial>()
            .add_message::<kuluu_render_core::snapshot::ToastEvent>()
            .init_resource::<VanaSky>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .init_resource::<crate::moon_material::MoonSpriteFrames>()
            .init_resource::<crate::moon_material::CelestialColorTables>()
            .init_resource::<crate::weather::ZoneWeather>()
            .init_resource::<crate::weather::ZoneDirectionalLighting>()
            .init_resource::<SceneLight>()
            .init_resource::<DatCelestials>()
            .add_systems(Update, sun_moon_system);
        let sun = app
            .world_mut()
            .spawn((IsSun, DirectionalLight::default(), Transform::default()))
            .id();
        let moon = app
            .world_mut()
            .spawn((IsMoon, DirectionalLight::default(), Transform::default()))
            .id();
        for (hour, indoors) in [
            (MORNING_HOUR, false),
            (NIGHT_HOUR, false),
            (NIGHT_HOUR, true),
            (NIGHT_HOUR, false),
            (NOON_VANA_HOUR, false),
        ] {
            let mut rec = terrain_rec(DIFFUSE, DIFFUSE, AMBIENT);
            rec.sunlight_diffuse_entity = DIFFUSE;
            rec.moonlight_diffuse_entity = DIFFUSE;
            rec.indoors = indoors;
            app.world_mut()
                .resource_mut::<crate::weather::ZoneWeather>()
                .current = Some(rec);
            app.insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                hour,
            ));
            // The clock jumps hours between frames; the scene light would swing over seconds.
            app.world_mut().resource_mut::<SceneLight>().snap_requested = true;
            app.update();
            let sky = app.world().resource::<VanaSky>();
            let sun_light = app.world().get::<DirectionalLight>(sun).unwrap();
            let moon_light = app.world().get::<DirectionalLight>(moon).unwrap();
            assert_eq!(
                sun_light.shadow_maps_enabled,
                !indoors && sky.sun_altitude > 0.0
            );
            assert_eq!(
                moon_light.shadow_maps_enabled,
                !indoors && sky.moon_altitude > 0.0
            );
            if !indoors {
                let model_dir = app
                    .world()
                    .resource::<crate::weather::ZoneDirectionalLighting>()
                    .model_dir;
                let active = if sun_light.shadow_maps_enabled {
                    sun
                } else {
                    moon
                };
                let to_light = app.world().get::<Transform>(active).unwrap().back();
                assert!(
                    to_light.distance(model_dir) < DIRECTION_EPSILON,
                    "hour {hour}: model light {model_dir:?} and shadow ray {to_light:?} disagree"
                );
            }
        }
    }

    #[test]
    fn the_sun_maps_draw_only_for_a_selected_caster() {
        use kuluu_render_core::graphics_settings::{
            DynamicLights, EnhancedGraphicsOwners, GraphicsSettings,
        };
        let mut app = App::new();
        app.insert_resource(EnhancedGraphicsOwners::all())
            .init_resource::<GraphicsSettings>()
            .add_systems(Update, gate_sun_moon_shadow_maps);
        let sun = app
            .world_mut()
            .spawn((
                IsSun,
                DirectionalLight {
                    illuminance: DAT_DIR_REF_LUX,
                    shadow_maps_enabled: true,
                    ..default()
                },
            ))
            .id();
        let maps = |app: &mut App| {
            app.update();
            app.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .shadow_maps_enabled
        };
        assert!(!maps(&mut app), "Reference settings");
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .dynamic_lights = DynamicLights::Enhanced;
        assert!(!maps(&mut app), "lamp shadows alone");
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .character_shadow_cast = true;
        assert!(maps(&mut app), "character sun shadows");
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .character_shadow_cast = false;
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .zone_shadow_cast = true;
        assert!(maps(&mut app), "scenery sun shadows");
    }

    fn terrain_rec(sun: [f32; 4], moon: [f32; 4], ambient: [f32; 4]) -> WeatherRecord {
        WeatherRecord {
            sunlight_diffuse_landscape: sun,
            moonlight_diffuse_landscape: moon,
            ambient_landscape: ambient,
            ..Default::default()
        }
    }

    // ZoneRenderer.cpp ZoneRenderer::RenderChunk2 — `positionedBlock->Area->GetWeatherDiffuseLights`
    // (XiArea.cpp XiArea::GetWeatherDiffuseLights) and `GetAmbient(_, 0)` (XiArea.cpp XiArea::GetAmbient) are the block's
    // AREA's env2 palette, so the terrain lights must move when the area does.
    #[test]
    fn landscape_lighting_reads_the_terrain_block_it_is_given() {
        let sun_dir = Vec3::Y;
        let moon_dir = Vec3::NEG_Y;

        let zone = terrain_rec(
            [0.9, 0.85, 0.7, 1.0],
            [0.2, 0.2, 0.4, 1.0],
            [0.6, 0.6, 0.6, 1.0],
        );
        let area = terrain_rec(
            [0.3, 0.1, 0.05, 1.0],
            [0.1, 0.0, 0.0, 1.0],
            [0.12, 0.08, 0.05, 1.0],
        );

        let zone_lit = landscape_lighting(&zone, sun_dir, moon_dir);
        let area_lit = landscape_lighting(&area, sun_dir, moon_dir);

        assert!((zone_lit.sun_k - 0.9).abs() < 1e-6);
        assert!((area_lit.sun_k - 0.3).abs() < 1e-6);
        assert!((area_lit.sun_color * area_lit.sun_k).distance(Vec3::new(0.3, 0.1, 0.05)) < 1e-6);
        assert!((area_lit.moon_color * area_lit.moon_k).distance(Vec3::new(0.1, 0.0, 0.0)) < 1e-6);
        assert!(area_lit.ambient.distance(Vec3::new(0.12, 0.08, 0.05)) < 1e-6);
        assert!(
            area_lit.ambient.length() < zone_lit.ambient.length(),
            "the darker area record must darken terrain ambient"
        );
    }

    // xim EnvironmentSection.kt getLightingParams — indoors the moon slot holds a signed direction,
    // not a color, so the indoor/outdoor split has to follow the record the terrain is
    // read from. Taking the zone's flag while reading an interior area's block would
    // publish those direction bytes as a moon color.
    #[test]
    fn landscape_lighting_takes_the_indoor_flag_from_its_own_record() {
        let sun_dir = Vec3::Y;
        let moon_dir = Vec3::NEG_Y;
        let mut indoor = terrain_rec([0.4, 0.4, 0.45, 1.0], [0.9, 0.0, 0.0, 1.0], [0.1; 4]);
        indoor.indoors = true;
        indoor.indoor_light_dir_landscape = [0.0, 1.0, 0.0];

        let lit = landscape_lighting(&indoor, sun_dir, moon_dir);
        assert_eq!(lit.moon_color, Vec3::ZERO);
        assert_eq!(lit.moon_k, 0.0);
        assert_eq!(lit.sun_dir, ffxi_dir_to_bevy([0.0, 1.0, 0.0]));
        assert!((lit.sun_k - 0.45).abs() < 1e-6);
    }

    /// Without weather, terrain and actors take their light from straight above at any hour.
    #[test]
    fn a_record_without_weather_lights_from_above() {
        let rec = WeatherRecord::without_weather();
        let sun_dir = Vec3::X;
        let lit = landscape_lighting(&rec, sun_dir, -sun_dir);
        assert_eq!((lit.sun_dir, lit.moon_dir), (Vec3::Y, Vec3::Y));
        assert!(lit.sun_k > 0.0 && lit.sun_k == lit.moon_k);
        let mut scene_light = SceneLight::default();
        scene_light.advance(0.0, sun_dir, -sun_dir, false, None);
        let (_, direction, colour) = actor_area_lighting(&rec, &scene_light);
        assert_eq!(direction, Vec3::NEG_Y.extend(0.0));
        assert_eq!(
            colour,
            Vec3::from_slice(&rec.sunlight_diffuse_entity[..3]).extend(1.0)
        );
    }

    /// A set sun or a set moon keeps its keyframe diffuse, so faces turned toward it stay lit.
    #[test]
    fn landscape_lighting_keeps_both_set_bodies_lit() {
        let rec = terrain_rec([0.9, 0.9, 0.9, 1.0], [0.3, 0.3, 0.5, 1.0], [0.2; 4]);
        let set_sun = Vec3::new(1.0, -0.2, 0.0).normalize();
        let lit = landscape_lighting(&rec, set_sun, -set_sun);
        assert!((lit.sun_k - 0.9).abs() < 1e-6);
        assert_eq!(lit.sun_dir, set_sun);
        assert!((lit.moon_k - 0.5).abs() < 1e-6);
        assert_eq!(lit.moon_dir, -set_sun);
    }

    // The terrain term the zone shader adds for one face: ambient plus each light's
    // clamped N.L times its colour.
    fn terrain_irradiance(lit: &LandscapeLighting, n: Vec3) -> Vec3 {
        lit.ambient
            + n.dot(lit.sun_dir).max(0.0) * lit.sun_color * lit.sun_k
            + n.dot(lit.moon_dir).max(0.0) * lit.moon_color * lit.moon_k
    }

    /// The stone floor of zone 182 lies in the `subl` area, whose own light shines up. The zone's
    /// light reaches it from above. The recorded frames show it 3.17, 3.16 and 2.50 times as
    /// bright as its ambient alone (docs/charts/world-render-zone-lit-area.md).
    #[test]
    fn a_floor_in_the_zone_lit_area_takes_the_zone_light_from_above() {
        use ffxi_dat::weather::{
            ambient_to_color, diffuse_to_color, indoor_light_direction, sample_weather_at,
            sample_zone_lit_area, ZoneLitActorSun,
        };
        let record = |sun: u32, direction: u32, ambient: u32| {
            [WeatherRecord {
                indoors: true,
                diffuse_mul_landscape: 2.0,
                sunlight_diffuse_landscape: diffuse_to_color(sun, 2.0),
                indoor_light_dir_landscape: indoor_light_direction(direction),
                ambient_landscape: ambient_to_color(ambient),
                ..WeatherRecord::default()
            }]
        };
        let zone = record(0x80_67_3F_54, 0x80_00_28_0C, 0x80_8F_52_64);
        let area = record(0x80_40_80_FF, 0x80_00_80_00, 0x80_A3_51_64);
        let irradiance = |rec: WeatherRecord, n: Vec3| {
            terrain_irradiance(&landscape_lighting(&rec, Vec3::X, Vec3::NEG_X), n)
        };
        let own = sample_weather_at(&area, 0.0).unwrap();
        let lit = sample_zone_lit_area(&area, &zone, 0.0, ZoneLitActorSun::Zone).unwrap();

        let ratio = irradiance(lit, Vec3::Y) / irradiance(own, Vec3::Y);
        let measured = Vec3::new(3.17, 3.16, 2.50);
        assert!(
            ((ratio - measured) / measured).abs().max_element() < 0.06,
            "{ratio}"
        );
        // The underside still takes the area's own light, and none of the zone's.
        let underside =
            irradiance(lit, Vec3::NEG_Y) - Vec3::from_slice(&lit.ambient_landscape[..3]);
        assert!(
            underside.distance(Vec3::from_slice(&own.sunlight_diffuse_landscape[..3])) < 1e-5,
            "{underside}"
        );
    }

    /// The sun and moon cross the horizon together at 06:00 and 18:00. With one record on
    /// both sides, no face may change brightness across the crossing.
    #[test]
    fn terrain_light_has_no_step_where_sun_and_moon_cross_the_horizon() {
        let rec = terrain_rec([1.29, 1.17, 0.76, 1.0], [0.78, 0.77, 0.60, 1.0], [0.43; 4]);
        let faces = [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::new(1.0, 1.0, 0.3).normalize(),
            Vec3::new(-1.0, 0.5, -0.2).normalize(),
        ];
        for crossing in [6.0_f32, 18.0] {
            let before = landscape_lighting(
                &rec,
                sun_direction(crossing - 0.01),
                -sun_direction(crossing - 0.01),
            );
            let after = landscape_lighting(
                &rec,
                sun_direction(crossing + 0.01),
                -sun_direction(crossing + 0.01),
            );
            for n in faces {
                let step = terrain_irradiance(&before, n).distance(terrain_irradiance(&after, n));
                assert!(step < 0.01, "{crossing}:00 face {n}: step {step}");
            }
        }
    }

    #[test]
    fn shared_terrain_lighting_is_independent_of_the_players_area() {
        const ZONE_SUN: [f32; 4] = [0.9, 0.88, 0.8, 1.0];
        const AREA_SUN: [f32; 4] = [0.25, 0.1, 0.05, 1.0];
        const ZONE_AMBIENT: [f32; 4] = [0.7, 0.7, 0.68, 1.0];
        const AREA_AMBIENT: [f32; 4] = [0.09, 0.06, 0.11, 1.0];
        const ENTITY_SUN: [f32; 4] = [0.5, 0.5, 0.5, 1.0];

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<StandardMaterial>()
            .init_asset::<crate::moon_material::MoonMaterial>()
            .add_message::<kuluu_render_core::snapshot::ToastEvent>()
            .init_resource::<VanaSky>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                NOON_VANA_HOUR,
            ))
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .init_resource::<crate::moon_material::MoonSpriteFrames>()
            .init_resource::<crate::moon_material::CelestialColorTables>()
            .init_resource::<crate::weather::ZoneWeather>()
            .init_resource::<crate::weather::ZoneDirectionalLighting>()
            .init_resource::<SceneLight>()
            .init_resource::<DatCelestials>()
            .add_systems(Update, sun_moon_system);

        let mut zone = terrain_rec(ZONE_SUN, [0.2, 0.2, 0.4, 1.0], ZONE_AMBIENT);
        zone.sunlight_diffuse_entity = ENTITY_SUN;
        app.world_mut()
            .resource_mut::<crate::weather::ZoneWeather>()
            .current = Some(zone);
        app.update();

        let zone_lit = *app
            .world()
            .resource::<crate::weather::ZoneDirectionalLighting>();
        assert!(zone_lit.valid);
        assert!(
            zone_lit.ambient_landscape.distance(Vec3::new(
                ZONE_AMBIENT[0],
                ZONE_AMBIENT[1],
                ZONE_AMBIENT[2]
            )) < 1e-6
        );

        let mut area = zone;
        area.sunlight_diffuse_landscape = AREA_SUN;
        area.ambient_landscape = AREA_AMBIENT;
        app.world_mut()
            .resource_mut::<crate::weather::ZoneWeather>()
            .area_current = Some(area);
        app.update();

        let area_lit = *app
            .world()
            .resource::<crate::weather::ZoneDirectionalLighting>();
        assert_eq!(area_lit.ambient_landscape, zone_lit.ambient_landscape);
        assert_eq!(area_lit.sun_color, zone_lit.sun_color);
        assert_eq!(area_lit.sun_k, zone_lit.sun_k);
        assert_eq!(
            area_lit.ambient_entity, zone_lit.ambient_entity,
            "the entity half is resolved per actor in retail and must stay zone-wide here"
        );
        assert_eq!(area_lit.model_color, zone_lit.model_color);
        assert_eq!(area_lit.model_k, zone_lit.model_k);
        assert_eq!(
            area_lit.zone_sun_k, zone_lit.zone_sun_k,
            "the whole-zone lamp gate must stay on the zone record"
        );
    }

    #[test]
    fn zone_sun_k_stays_on_the_zone_record_inside_a_sunless_area() {
        const ZONE_SUN: [f32; 4] = [0.9, 0.88, 0.8, 1.0];
        const SUNLESS: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<StandardMaterial>()
            .init_asset::<crate::moon_material::MoonMaterial>()
            .add_message::<kuluu_render_core::snapshot::ToastEvent>()
            .init_resource::<VanaSky>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                NOON_VANA_HOUR,
            ))
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .init_resource::<crate::moon_material::MoonSpriteFrames>()
            .init_resource::<crate::moon_material::CelestialColorTables>()
            .init_resource::<crate::weather::ZoneWeather>()
            .init_resource::<crate::weather::ZoneDirectionalLighting>()
            .init_resource::<SceneLight>()
            .init_resource::<DatCelestials>()
            .add_systems(Update, sun_moon_system);

        let zone = terrain_rec(ZONE_SUN, [0.2, 0.2, 0.4, 1.0], [0.7; 4]);
        let mut area = zone;
        area.sunlight_diffuse_landscape = SUNLESS;
        {
            let mut weather = app
                .world_mut()
                .resource_mut::<crate::weather::ZoneWeather>();
            weather.current = Some(zone);
            weather.area_current = Some(area);
        }
        app.update();

        let lit = *app
            .world()
            .resource::<crate::weather::ZoneDirectionalLighting>();
        assert_eq!(lit.sun_k, lit.zone_sun_k);
        assert!(
            (lit.zone_sun_k - ZONE_SUN[0]).abs() < 1e-6,
            "the whole-zone lamp gate must still see the zone's daylight sun: {}",
            lit.zone_sun_k
        );
    }

    #[test]
    fn diffuse_to_light_max_normalizes_and_preserves_product() {
        let (hue, k) = diffuse_to_light([0.5, 0.25, 0.0]);
        assert!((k - 0.5).abs() < 1e-6);
        assert!((hue.x * k - 0.5).abs() < 1e-6);
        assert!((hue.y * k - 0.25).abs() < 1e-6);
        assert_eq!(hue.z, 0.0);

        let (hue0, k0) = diffuse_to_light([0.0, 0.0, 0.0]);
        assert_eq!(hue0, Vec3::ZERO);
        assert_eq!(k0, 0.0);
    }

    #[test]
    fn diffuse_to_light_keeps_overbright_brightness() {
        let (hue, k) = diffuse_to_light([1.118, 0.7, 0.5]);
        assert!((k - 1.118).abs() < 1e-6);
        assert!((hue * k).distance(Vec3::new(1.118, 0.7, 0.5)) < 1e-6);
    }

    // research/xim EnvironmentManager.kt getSunPosition — the arc is a unit circle in the FFXI XY
    // plane. An earlier revision carried a +0.25 z tilt, which pushed the sun (and the
    // lens flare and the Sun-attached weather generators, which all read this) off retail's
    // path and out of the plane the moon shares.
    #[test]
    fn sun_arc_is_the_untilted_retail_circle() {
        for hour in 0..24 {
            let d = sun_direction(hour as f32);
            assert!(d.z.abs() < 1e-6, "hour {hour}: retail's arc has no z tilt");
            assert!(
                (d.length() - 1.0).abs() < 1e-6,
                "hour {hour}: not unit length"
            );
        }
        // Midnight below, noon overhead, and the east->west swing through the horizon.
        assert!(sun_direction(0.0).distance(Vec3::NEG_Y) < 1e-6);
        assert!(sun_direction(12.0).distance(Vec3::Y) < 1e-6);
        assert!(sun_direction(6.0).distance(Vec3::X) < 1e-6);
        assert!(sun_direction(18.0).distance(Vec3::NEG_X) < 1e-6);
    }

    // The reference's to-sun vectors in FFXI axes (Y down), from
    // docs/sun-direction-observations-20261129.json unit_test_vectors_ffxi_y_down.
    #[test]
    fn sun_direction_matches_the_reference_vectors() {
        let ffxi_to_bevy = |v: [f32; 3]| Vec3::new(v[0], -v[1], -v[2]);
        let cases = [
            (0.0, 0.0, [0.0, 1.0, 0.0]),
            (6.0, 0.0, [1.0, 0.0, 0.0]),
            (8.0, 0.0, [0.866_025, -0.5, 0.0]),
            (12.0, 0.0, [0.0, -1.0, 0.0]),
            (16.0, 0.0, [-0.866_025, -0.5, 0.0]),
            (18.0, 0.0, [-1.0, 0.0, 0.0]),
            (12.0, 36.0, [0.0, -0.809_017, -0.587_785]),
            (8.0, 36.0, [0.866_025, -0.404_508, -0.293_893]),
        ];
        for (hour, tilt, ffxi) in cases {
            let got = tilted_sun_direction(hour, tilt);
            assert!(
                got.distance(ffxi_to_bevy(ffxi)) < 1e-5,
                "hour {hour} tilt {tilt}: {got:?}"
            );
        }
        // Live Selbina samples: clock ticks and the measured to-sun vector.
        for (ticks, ffxi) in [
            (1_785_960.0, [0.8288, -0.5596, 0.0]),
            (2_631_780.0, [-0.0482, -0.9988, 0.0]),
            (3_248_100.0, [-0.7140, -0.7001, 0.0]),
            (3_639_780.0, [-0.9551, -0.2964, 0.0]),
            (4_660_080.0, [-0.5932, 0.8050, 0.0]),
        ] {
            let got = sun_direction(ticks / CLOCK_TICKS_PER_HOUR);
            assert!(
                got.distance(ffxi_to_bevy(ffxi)) < 2e-4,
                "ticks {ticks}: {got:?}"
            );
        }
    }

    #[test]
    fn zone_celestial_fixes_the_bodies_and_keeps_the_live_hour() {
        let mut sky = vana_sky_from_unix(EARTH_EPOCH_UNIX as f64);
        sky.hour = 21.0;
        let escha = ZoneCelestial {
            tilt_deg: 0.0,
            clock_override_hour: Some(10.0),
        };
        escha.place_bodies(&mut sky);
        assert_eq!(sky.hour, 21.0);
        assert!(sky.sun_direction.distance(sun_direction(10.0)) < 1e-6);
        assert!(sky.sun_altitude > 0.0 && sky.moon_altitude < 0.0);

        let mut untilted = sky;
        ZoneCelestial::default().place_bodies(&mut untilted);
        assert!(untilted.sun_direction.distance(sun_direction(21.0)) < 1e-6);
        assert!(untilted.sun_altitude < 0.0);
    }

    // Zone 291 at 16.844: the reference light 1 travels (-0.9545, -0.2412, -0.1752) in FFXI
    // axes, the reverse of its sun light (draw #30 of the kuluu-next-fk50.168 frame).
    #[test]
    fn the_moon_is_opposite_the_sun_in_a_tilted_zone() {
        let mut sky = vana_sky_from_unix(EARTH_EPOCH_UNIX as f64);
        sky.hour = 16.844;
        ZoneCelestial {
            tilt_deg: 36.0,
            clock_override_hour: None,
        }
        .place_bodies(&mut sky);
        let toward_moon_ffxi = Vec3::new(0.9545, 0.2412, 0.1752);
        let want = Vec3::new(toward_moon_ffxi.x, -toward_moon_ffxi.y, -toward_moon_ffxi.z);
        assert!(
            sky.moon_direction().distance(want) < 2e-3,
            "{:?}",
            sky.moon_direction()
        );
    }

    // Retail-byte guard (skips without an install): the shipped `@ini` stages of the
    // recorded zones, and none in Selbina.
    #[test]
    fn real_dat_zone_init_routines_set_the_sun_inputs() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let read = |zone: u16| {
            let id = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None).unwrap();
            let loc = root.resolve(id).unwrap();
            ZoneCelestial::from_zone_dat(&std::fs::read(loc.path_under(&root)).unwrap())
        };
        let tilted = |tilt_deg| ZoneCelestial {
            tilt_deg,
            clock_override_hour: None,
        };
        let fixed = |hour| ZoneCelestial {
            tilt_deg: 0.0,
            clock_override_hour: Some(hour),
        };
        assert_eq!(read(248), ZoneCelestial::default());
        assert_eq!(read(291), tilted(36.0));
        assert_eq!(read(292), tilted(36.0));
        assert_eq!(read(288), fixed(10.0));
        assert_eq!(read(289), fixed(10.0));
        assert_eq!(read(293), fixed(14.0));
    }

    #[test]
    fn noon_sun_is_overhead() {
        let sky = vana_sky_from_unix((EARTH_EPOCH_UNIX + 12 * 144) as f64);
        assert!((sky.hour - 12.0).abs() < 0.01);
        assert!(sky.sun_altitude > 1.5);
    }

    #[test]
    fn moon_phase_matches_lsb_formula() {
        let v_day = EARTH_SECS_PER_VANA_DAY;
        let sky = vana_sky_from_unix((EARTH_EPOCH_UNIX + 4 * v_day) as f64);
        assert!(
            sky.moon_illumination < 0.05,
            "expected new moon at V-day 4, got illumination {}",
            sky.moon_illumination
        );

        let sky = vana_sky_from_unix((EARTH_EPOCH_UNIX + 46 * v_day) as f64);
        assert!(
            sky.moon_illumination > 0.95,
            "expected full moon at V-day 46, got illumination {}",
            sky.moon_illumination
        );
    }

    #[test]
    fn midnight_sun_is_below() {
        let sky = vana_sky_from_unix(EARTH_EPOCH_UNIX as f64);
        assert!(sky.sun_altitude < 0.0);

        assert!(sky.moon_altitude > 0.0);
    }

    #[test]
    fn moon_phase_frame_matches_xim_enum() {
        // moon_phase 0 == full (frame 6), 0.5 == new (frame 0); quarters at 3/9.
        assert_eq!(moon_phase_frame(0.0), 6);
        assert_eq!(moon_phase_frame(0.5), 0);
        assert_eq!(moon_phase_frame(0.75), 3); // waxing first-quarter
        assert_eq!(moon_phase_frame(0.25), 9); // waning last-quarter
        for k in 0..84 {
            let f = moon_phase_frame(k as f32 / 84.0);
            assert!(f < 12, "frame {f} out of range at daysmod {k}");
        }
    }

    #[test]
    fn moon_phase_cycles_every_84_v_days() {
        let one_v_day = EARTH_SECS_PER_VANA_DAY;
        let s0 = vana_sky_from_unix(EARTH_EPOCH_UNIX as f64);
        let s84 = vana_sky_from_unix((EARTH_EPOCH_UNIX + 84 * one_v_day) as f64);
        assert!((s0.moon_phase - s84.moon_phase).abs() < 1e-4);
    }

    #[test]
    fn hour_advances_smoothly_within_a_second() {
        let base = EARTH_EPOCH_UNIX as f64 + 6.0;
        let a = vana_sky_from_unix(base);
        let b = vana_sky_from_unix(base + 0.1);
        assert!(a.hour != b.hour, "hour did not advance sub-second");
    }
}
