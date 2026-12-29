use std::task::Poll;

use bevy::asset::{embedded_asset, AssetServer};
use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::Core3d;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    binding_types::{
        sampler, texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer,
    },
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, FragmentState, MultisampleState, Operations, PipelineCache,
    PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
    SamplerBindingType, ShaderStages, ShaderType, TextureFormat, TextureSampleType, UniformBuffer,
    VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Extract, RenderApp, RenderStartup};

use ffxi_dat::weather::WeatherTypeId;
use kuluu_render_core::processed_frame_order::{
    configure_processed_frame_order, ProcessedFramePass,
};
use kuluu_render_gfx::sun_moon::{moon_phase_frame, vana_day_index, VanaSky};
use kuluu_render_gfx::weather_transition::{WeatherTransition, WeatherTransitionSet};
use kuluu_render_gfx::zone_dat::{
    require_zone_dats, MainThreadWork, ZoneDat, ZoneDatJob, ZoneDatSet, ZoneDats,
};

// Max lf0x flare elements packed into the uniform chain. The longest retail chain measured
// across the zone DATs is 26 meshes (lf03, file 201), so 32 covers every shipped sheet with
// headroom; extra slots stay inert (count gates them).
pub const MAX_FLARE_ELEMENTS: usize = 32;

// The reference's Selbina suny/lf01 draw places each vertex at the anchor plus
// (x * width / 16, y * height / 16) pixels, with mesh +y pointing down the screen. Dividing
// mesh units by this yields screen-UV directly, which is what the shader consumes.
const LENS_FLARE_SCREEN_UNITS: f32 = 16.0;

#[derive(Clone, Debug, ShaderType)]
pub struct LensFlareUniform {
    // xy = the sun's screen position in UV (y down), projected from the render-world view so
    // the flare cannot lag the camera; zw = target size in pixels.
    pub sun: Vec4,

    // xy = scene-depth pixels per target pixel (below 1 where an upscaler renders depth into a
    // top-left sub-rect); z = near plane; w = SKY_DEPTH_DISTANCE.
    pub depth: Vec4,

    // xy = view-space ray slope per NDC unit, the reciprocal clip_from_view diagonal; zw unused.
    pub ray_slope: Vec4,

    /// The stage-1 TEXTUREFACTOR F: the 0x39 generator's sec2 0x16 colour, byte/255. Only its
    /// alpha enters the observed chain. It carries the chain's weather weight.
    pub texture_factor: Vec4,

    // x = element count, yzw unused.
    pub flare_params: Vec4,

    /// The full-screen sun glare: rgb = levels added per unit of visible count, from
    /// [`sun_glare_rate`]; w unused.
    pub glare: Vec4,

    // Per-element: x = offset fraction along sun->opposite; yz = half-size in screen-UV;
    // w unused.
    pub offsets: [Vec4; MAX_FLARE_ELEMENTS],

    // Per-element xy = quad centre relative to its anchor, in screen-UV; zw unused.
    pub centre: [Vec4; MAX_FLARE_ELEMENTS],

    // Per-element UV sub-rect (u0,v0,u1,v1) into the lf0x texture.
    pub frame_uv: [Vec4; MAX_FLARE_ELEMENTS],

    /// Per-element stage-0 D: the mesh's authored vertex colour over
    /// [`ffxi_dat::d3m::VERTEX_COLOR_DIVISOR`], which is where the chain's core/halo/ghost
    /// intensity ramp lives.
    pub element_color: [Vec4; MAX_FLARE_ELEMENTS],
}

impl Default for LensFlareUniform {
    fn default() -> Self {
        Self {
            sun: Vec4::ZERO,
            depth: Vec4::ZERO,
            ray_slope: Vec4::ZERO,
            texture_factor: Vec4::ONE,
            flare_params: Vec4::ZERO,
            glare: Vec4::ZERO,
            offsets: [Vec4::ZERO; MAX_FLARE_ELEMENTS],
            centre: [Vec4::ZERO; MAX_FLARE_ELEMENTS],
            frame_uv: [Vec4::new(0.0, 0.0, 1.0, 1.0); MAX_FLARE_ELEMENTS],
            element_color: [Vec4::ONE; MAX_FLARE_ELEMENTS],
        }
    }
}

// The reference scales the flare by the depth-tested fraction of a box centred on the sun, W/16 by
// H/16 of the viewport (paired live read: 80x45 at 1280x720, 64x48 at 1024x768;
// docs/sun-glare-box-paired-observations-survey-67d9-p45-20261205.json). The pass samples the scene
// depth at the centre of each cell of a 16x9 grid over the box (lens_flare.wesl
// sun_box_visible_fraction). Taps off screen or in front of the sky count as hidden, so clipping
// and occlusion share one fraction. The shader repeats these constants.
pub const SUN_BOX_HALF_FRACTION: f32 = 1.0 / 32.0;
pub const SUN_BOX_COLUMNS: u32 = 16;
pub const SUN_BOX_ROWS: u32 = 9;

/// Half-size of the sun visibility box, in the pixels of a render target `size` pixels large.
///
/// `lens_flare.wesl` `sun_box_visible_fraction` computes the same value on the GPU. Harness
/// readers use this function to report the box without reading the shader.
pub fn sun_box_half_px(size: Vec2) -> Vec2 {
    size * SUN_BOX_HALF_FRACTION
}

/// The glare colour byte when the flare generator's glare colour is zero, as the reference reads
/// it. Kuluu does not read the generator's own glare colour, so this byte is always used.
pub const DEFAULT_GLARE_COLOUR: u8 = 0x80;

/// The visible count of a sun box with every sample on sky. The reference counts 64 samples,
/// each adding 4.
pub const FULL_SUN_COUNT: u32 = 256;

/// The reference's visible count, 0 to 256 in steps of 4, for a visible fraction of the box.
/// `lens_flare.wesl` `fs` repeats this rule.
pub fn sun_box_count(visible: f32) -> u32 {
    (visible.clamp(0.0, 1.0) * 64.0).floor() as u32 * 4
}

/// The sun's distance from the screen centre, each axis over its half-size, for a sun at
/// screen UV `sun` (y down). A sun in a screen corner is at sqrt(2).
pub fn sun_glare_distance(sun: Vec2) -> f32 {
    ((sun - Vec2::splat(0.5)) * 2.0).length()
}

/// The glare levels added per unit of visible count, for each channel of `colour`, with the sun
/// at distance `r` from the screen centre.
///
/// The rule is in docs/sun-lens-flare-research-20261202.md section 4: the glare is
/// colour x max(0, 1 - 2r/3) x 0.5 x (count / 8) / 128 display levels, truncated.
/// It is 16 levels at the centre with the default colour and a full count, and 0 from r = 1.5.
pub fn sun_glare_rate(colour: [u8; 3], r: f32) -> Vec3 {
    let falloff = (1.0 - r * 2.0 / 3.0).max(0.0);
    Vec3::from_array(colour.map(f32::from)) * falloff * 0.5 / 8.0 / 128.0
}

/// The glare one channel adds, in display levels, for a channel `rate` from [`sun_glare_rate`]
/// and a visible `count`. `lens_flare.wesl` `fs` repeats this rule.
pub fn sun_glare_level(rate: f32, count: u32) -> u8 {
    (rate * count.min(FULL_SUN_COUNT) as f32).floor().min(255.0) as u8
}

// Eye distance from which scene depth counts as sky. The opaque sky dome
// (skybox::SKYBOX_RADIUS) and the opaque sun disc write depth, but must not occlude the sun box.
// The disc's near surface is the closest of them; clouds, stars and the moon blend without
// writing depth. World geometry is drawn well inside this distance, since zone draw distances
// are hundreds of yalms.
const SKY_DEPTH_DISTANCE: f32 = kuluu_render_gfx::sun_moon::SKY_RADIUS
    - kuluu_render_gfx::sun_moon::SUN_DISC_RADIUS
    - SKY_DEPTH_MARGIN;
const SKY_DEPTH_MARGIN: f32 = 10.0;

// The chains of every weather set the transition still draws. A chain is empty where a set ships
// no lens-flare generator for that body, which is where retail draws no flare at all.
#[derive(Resource, Default, Clone)]
pub struct LensFlareSheet {
    sets: Vec<FlareSet>,
}

// One weather set's chains, one per celestial body.
#[derive(Clone)]
struct FlareSet {
    weather: ffxi_dat::weather::WeatherTypeId,
    sun: FlareChain,
    // The moon halo (Selbina's `kas1` with sheet `molf`). The reference draws it through the
    // same flare and full-screen glare path as the sun's chain.
    moon: FlareChain,
}

impl FlareSet {
    fn chain(&self, body: CelestialBody) -> &FlareChain {
        match body {
            CelestialBody::Sun => &self.sun,
            CelestialBody::Moon => &self.moon,
        }
    }
}

/// The weather sets the flare draws and each one's share, newest first. `sources` are the
/// transition's weathers with their weights, and `resolve` names the set the zone reads for a
/// weather.
///
/// The reference draws both chains during a change between two sets, and scales each generator's
/// TEXTUREFACTOR alpha by its share. A newer weather that reads the same set as an older one
/// replaces it, so the set restarts from the newer share
/// (docs/weather-flare-transition-paired-implement-b978-w34-20261222.json).
fn flare_set_shares(
    sources: impl Iterator<Item = (ffxi_dat::weather::WeatherTypeId, f32)>,
    resolve: impl Fn(ffxi_dat::weather::WeatherTypeId) -> ffxi_dat::weather::WeatherTypeId,
) -> Vec<(ffxi_dat::weather::WeatherTypeId, f32)> {
    let mut shares: Vec<(ffxi_dat::weather::WeatherTypeId, f32)> = Vec::new();
    for (weather, weight) in sources {
        let set = resolve(weather);
        if !shares.iter().any(|(s, _)| *s == set) {
            shares.push((set, weight.clamp(0.0, 1.0)));
        }
    }
    shares
}

// The shares for this frame. With no transition yet, the zone's live set holds the whole sky.
fn live_flare_shares(
    transition: &WeatherTransition,
    zone_weather: &kuluu_render_gfx::weather::ZoneWeather,
) -> Vec<(ffxi_dat::weather::WeatherTypeId, f32)> {
    let shares = flare_set_shares(transition.weights(), |w| {
        zone_weather.resolved_weather_type(w)
    });
    if !shares.is_empty() {
        return shares;
    }
    let weather = zone_weather
        .active_weather_type()
        .unwrap_or(ffxi_dat::weather::WEATHER_TYPE_FALLBACK);
    vec![(weather, 1.0)]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CelestialBody {
    Sun,
    Moon,
}

// One chain's drawable quads, generator TEXTUREFACTOR and texture.
#[derive(Default, Clone)]
struct FlareChain {
    elements: Vec<FlareElement>,
    texture_factor: Vec4,
    modulation: FlareModulation,
    texture: Option<Handle<Image>>,
}

// What the generator's updaters do to its colour each frame.
#[derive(Default, Clone)]
struct FlareModulation {
    day_of_week: Option<[[f32; 4]; ffxi_dat::particle_gen::DAYS_OF_WEEK]>,
    moon_phase: Option<[[f32; 4]; ffxi_dat::particle_gen::MOON_PHASES]>,
    tod_alpha: Option<ffxi_dat::particle_gen::KeyFrameTrack>,
}

impl FlareModulation {
    // The stage-1 TEXTUREFACTOR this frame: the authored colour, its alpha scaled by the
    // time-of-day track, then 2x modulated by the weekday and moon-phase tables.
    fn apply(&self, colour: Vec4, day_index: u64, moon_phase: f32, day_fraction: f32) -> Vec4 {
        let mut out = colour;
        if let Some(track) = &self.tod_alpha {
            out.w *= track.sample(day_fraction);
        }
        if let Some(table) = self.day_of_week {
            out *= Vec4::from_array(table[day_index as usize % table.len()]) * 2.0;
        }
        if let Some(table) = self.moon_phase {
            out *= Vec4::from_array(table[moon_phase_frame(moon_phase)]) * 2.0;
        }
        out.clamp(Vec4::ZERO, Vec4::ONE)
    }
}

// One drawable quad of the chain, in the units the shader consumes.
#[derive(Clone)]
struct FlareElement {
    offset: f32,
    centre: Vec2,
    half: Vec2,
    frame_uv: Vec4,
    color: Vec4,
}

// This frame's flares: every live set's chain for the sun and for the moon, wherever that body
// is. The pass applies the behind-eye test, occlusion and screen-edge clipping itself.
#[derive(Resource, Default, Clone)]
pub struct LensFlareFrame(Vec<FlaringChain>);

#[derive(Clone, Copy)]
struct FlaringChain {
    body: CelestialBody,
    set: ffxi_dat::weather::WeatherTypeId,
    direction: Vec3,
    texture_factor: Vec4,
    weight: f32,
}

/// The reference has no altitude test on the flare. A body under the horizon is hidden only by
/// what covers its visibility box, so the flare fades as the box sinks behind the sea
/// (docs/sun-flare-below-horizon-paired-implement-084c-w383-20261225.json).
pub fn lens_flare_system(
    sky: Res<VanaSky>,
    sky_fx: Option<Res<kuluu_render_gfx::sun_moon::SkyFxOverride>>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    sheet: Res<LensFlareSheet>,
    transition: Res<WeatherTransition>,
    zone_weather: Res<kuluu_render_gfx::weather::ZoneWeather>,
    mut frame: ResMut<LensFlareFrame>,
) {
    frame.0.clear();
    let pinned = sky_fx.map(|ov| *ov).unwrap_or_default();
    let bodies = [
        (CelestialBody::Sun, sky.sun_direction, pinned.sun),
        (CelestialBody::Moon, sky.moon_direction(), pinned.moon),
    ];
    for (set, weight) in live_flare_shares(&transition, &zone_weather) {
        if weight <= 0.0 {
            continue;
        }
        let Some(flare_set) = sheet.sets.iter().find(|s| s.weather == set) else {
            continue;
        };
        for (body, direction, switched_off) in bodies {
            let chain = flare_set.chain(body);
            if switched_off || chain.elements.is_empty() {
                continue;
            }
            let mut texture_factor = chain.modulation.apply(
                chain.texture_factor,
                vana_day_index(&vana_clock),
                sky.moon_phase,
                sky.hour / 24.0,
            );
            texture_factor.w *= weight;
            frame.0.push(FlaringChain {
                body,
                set,
                direction,
                texture_factor,
                weight,
            });
        }
    }
}

/// Each weather ships its own flare chain under `weat/<weather>/lf0x`: Selbina has six, from
/// suny/lf01 (17 meshes) to clod/lf03 (26). The reference's sunny-weather frame draws exactly
/// the 18 authored quads of suny/lf01, so the chain comes from the Sun-attached 0x39 generator
/// in the active weather's directory. The moon's chain comes from the Moon-attached one.
///
/// The sheet and its texture resolve by name across the whole `weat` container, first match in
/// file order, as the weather set's meshes and textures do (`ffxi_dat::weather::WeatSet`).
/// Selbina's mist generator names `lf03`, which binds clod's 26-mesh sheet, not mist's own.
/// Only meshes and textures were observed resolving this way; sprite sheets follow by analogy.
fn weather_lens_flare_sheet(
    dat_bytes: &[u8],
    weather: ffxi_dat::weather::WeatherTypeId,
    body: CelestialBody,
) -> Option<(
    ffxi_dat::sprite_sheet::LensFlareSheet,
    ffxi_dat::particle_gen::LensFlareGeneratorDef,
)> {
    use ffxi_dat::particle_gen::{AttachType, LensFlareGeneratorDef};

    let attach = match body {
        CelestialBody::Sun => AttachType::Sun,
        CelestialBody::Moon => AttachType::Moon,
    };
    let tree = ffxi_dat::chunk::walk_tree(dat_bytes);
    let set = ffxi_dat::weather::find_weat_set(&tree, weather)?;
    let generator = ffxi_dat::chunk::walk(&dat_bytes[set.dir.byte_span()])
        .filter_map(Result::ok)
        .filter(|c| ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator))
        .filter_map(|c| LensFlareGeneratorDef::parse(c.data).ok().flatten())
        .find(|g| g.attach_type == attach)?;
    let sheet = ffxi_dat::sprite_sheet::extract_lens_flare_sheet(
        &dat_bytes[set.weat.byte_span()],
        generator.sheet_id,
    )?;
    Some((sheet, generator))
}

// The alpha track the generator arms, from the weather directory first and then the whole `weat`
// container, the order the celestial generators' tracks resolve in.
fn weather_flare_alpha_track(
    dat_bytes: &[u8],
    weather: ffxi_dat::weather::WeatherTypeId,
    name: [u8; 4],
) -> Option<ffxi_dat::particle_gen::KeyFrameTrack> {
    let tree = ffxi_dat::chunk::walk_tree(dat_bytes);
    let set = ffxi_dat::weather::find_weat_set(&tree, weather)?;
    [set.dir.byte_span(), set.weat.byte_span()]
        .into_iter()
        .find_map(|span| {
            ffxi_dat::chunk::walk(&dat_bytes[span])
                .filter_map(Result::ok)
                .find(|c| {
                    ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::KeyFrame)
                        && c.name == name
                })
                .map(|c| ffxi_dat::particle_gen::KeyFrameTrack::parse(c.data))
        })
}

// Load the lf0x lens-flare sprite sheets (per-quad anchors, extents, UV frames and colours, plus
// their textures) of every live weather set from the zone DAT, mirroring
// moon_material::load_moon_sprite_sheet.
fn load_lens_flare_sheet(
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    zone_weather: Res<kuluu_render_gfx::weather::ZoneWeather>,
    transition: Res<WeatherTransition>,
    dats: Res<ZoneDats>,
    mut sheet_res: ResMut<LensFlareSheet>,
    mut images: ResMut<Assets<Image>>,
    mut loaded_zone: Local<Option<u32>>,
    mut job: Local<ZoneDatJob<(u32, Vec<WeatherTypeId>), Vec<ReadFlareSet>>>,
) {
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    let live: Vec<_> = live_flare_shares(&transition, &zone_weather)
        .into_iter()
        .map(|(set, _)| set)
        .collect();
    let same_zone = *loaded_zone == current;
    if same_zone
        && live.len() == sheet_res.sets.len()
        && live
            .iter()
            .all(|w| sheet_res.sets.iter().any(|s| s.weather == *w))
    {
        return;
    }
    if !same_zone {
        *loaded_zone = current;
        sheet_res.sets.clear();
    }
    sheet_res.sets.retain(|s| live.contains(&s.weather));
    let missing: Vec<WeatherTypeId> = live
        .into_iter()
        .filter(|weather| !sheet_res.sets.iter().any(|s| s.weather == *weather))
        .collect();
    let (false, Poll::Ready(dat)) = (missing.is_empty(), dats.poll(current)) else {
        return;
    };
    let read = match dat {
        Some(dat) => {
            let key = (dat.file_id(), missing.clone());
            job.poll(&dats, "lens_flare", key, move || {
                read_flare_sets(&dat, missing)
            })
        }
        None => Some(
            missing
                .into_iter()
                .map(|weather| (weather, None, None))
                .collect(),
        ),
    };
    let Some(read) = read else {
        return;
    };
    let _work = MainThreadWork::start("lens_flare", current);
    for (weather, sun, moon) in read {
        let mut chain = |read: Option<(FlareChain, Image)>| {
            read.map(|(chain, image)| FlareChain {
                texture: Some(images.add(image)),
                ..chain
            })
            .unwrap_or_default()
        };
        let set = FlareSet {
            weather,
            sun: chain(sun),
            moon: chain(moon),
        };
        sheet_res.sets.push(set);
    }
}

/// One weather's sun and moon chains, each with the texture its chain has no handle for yet.
type ReadFlareSet = (
    WeatherTypeId,
    Option<(FlareChain, Image)>,
    Option<(FlareChain, Image)>,
);

/// Reads the chains of each of `weathers`. The texture search decodes every graphic of the
/// `weat` container ahead of the one it wants, so this runs in a job.
fn read_flare_sets(dat: &ZoneDat, weathers: Vec<WeatherTypeId>) -> Vec<ReadFlareSet> {
    weathers
        .into_iter()
        .map(|weather| {
            let chain = |body| read_flare_chain(dat.bytes(), weather, body);
            (
                weather,
                chain(CelestialBody::Sun),
                chain(CelestialBody::Moon),
            )
        })
        .collect()
}

fn read_flare_chain(
    bytes: &[u8],
    weather: WeatherTypeId,
    body: CelestialBody,
) -> Option<(FlareChain, Image)> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::ImageSampler;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    let (sheet, generator) = weather_lens_flare_sheet(bytes, weather, body)?;
    // Retail multiplies each quad by the screen-derived draw scale, so a quad with no extent
    // covers no pixels — the shipped chains are padded with them (20 of lf03's 26 meshes).
    // Dropping them here keeps the shader's `(uv - pos) / half` off a division by zero.
    let mut elements: Vec<FlareElement> = sheet
        .quads
        .iter()
        .filter_map(|q| {
            let half = Vec2::from_array(q.half_extent) / LENS_FLARE_SCREEN_UNITS;
            (half.x > 0.0 && half.y > 0.0).then(|| FlareElement {
                offset: q.offset,
                centre: Vec2::from_array(q.centre) / LENS_FLARE_SCREEN_UNITS,
                half,
                frame_uv: Vec4::new(q.uv.u0, q.uv.v0, q.uv.u1, q.uv.v1),
                color: Vec4::new(
                    q.color[0] as f32,
                    q.color[1] as f32,
                    q.color[2] as f32,
                    q.color[3] as f32,
                ) / ffxi_dat::d3m::VERTEX_COLOR_DIVISOR,
            })
        })
        .collect();
    if elements.len() > MAX_FLARE_ELEMENTS {
        warn!(
            elements = elements.len(),
            cap = MAX_FLARE_ELEMENTS,
            "lens flare: chain truncated"
        );
        elements.truncate(MAX_FLARE_ELEMENTS);
    }

    // No ffxi_alpha_remap here, unlike the moon sheet: both stages of the flare chain are
    // MODULATE2X, which already reads the half-range 0x80 alpha as full. The texels stay
    // unconverted bytes (no sRGB view), as the reference's stages combine them.
    let mut image = Image::new(
        Extent3d {
            width: sheet.texture.width,
            height: sheet.texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        sheet.texture.rgba.clone(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();

    info!(
        elements = elements.len(),
        meshes = sheet.mesh_count,
        tex = format!("{}×{}", sheet.texture.width, sheet.texture.height),
        weather = %String::from_utf8_lossy(&weather),
        ?body,
        "lens flare: loaded weather flare sheet"
    );

    let chain = FlareChain {
        elements,
        texture_factor: Vec4::from_array(generator.texture_factor),
        modulation: FlareModulation {
            day_of_week: generator.day_of_week_color,
            moon_phase: generator.moon_phase_color,
            tod_alpha: generator
                .tod_alpha_track
                .and_then(|name| weather_flare_alpha_track(bytes, weather, name)),
        },
        texture: None,
    };
    Some((chain, image))
}

// Render-world snapshot of the live chains and this frame's sun, taken in ExtractSchedule.
#[derive(Resource, Default)]
struct LensFlarePassData {
    chains: Vec<ExtractedChain>,
    // Only the primary zone view carries the flare.
    operator_cam: Option<Entity>,
}

struct ExtractedChain {
    uniform: LensFlareUniform,
    texture: AssetId<Image>,
    // The chain's weather share, which also scales its glare.
    weight: f32,
    // Toward the chain's body.
    direction: Vec3,
}

fn extract_lens_flare(
    mut data: ResMut<LensFlarePassData>,
    sheet: Extract<Res<LensFlareSheet>>,
    frame: Extract<Res<LensFlareFrame>>,
    zone_cameras: Extract<Query<Entity, With<kuluu_render_gfx::weather::ZoneViewCamera>>>,
) {
    data.operator_cam = zone_cameras.iter().next();
    data.chains.clear();
    for flare in &frame.0 {
        let Some(chain) = sheet
            .sets
            .iter()
            .find(|s| s.weather == flare.set)
            .map(|s| s.chain(flare.body))
        else {
            continue;
        };
        let Some(texture) = chain.texture.as_ref().map(Handle::id) else {
            continue;
        };
        let mut u = LensFlareUniform {
            texture_factor: flare.texture_factor,
            ..default()
        };
        u.flare_params.x = chain.elements.len() as f32;
        for (i, e) in chain.elements.iter().enumerate() {
            u.offsets[i] = Vec4::new(e.offset, e.half.x, e.half.y, 0.0);
            u.centre[i] = e.centre.extend(0.0).extend(0.0);
            u.frame_uv[i] = e.frame_uv;
            u.element_color[i] = e.color;
        }
        data.chains.push(ExtractedChain {
            uniform: u,
            texture,
            weight: flare.weight,
            direction: flare.direction,
        });
    }
}

// The flaring body's screen position in UV (y down) for one view, or None when it lies behind the
// eye. The world point sits at the skybox radius so the flare lands on the drawn disc.
fn sun_screen_uv(view: &ExtractedView, sun_dir: Vec3) -> Option<Vec2> {
    let eye = view.world_from_view.translation();
    let sun_world = eye + sun_dir * kuluu_render_gfx::sun_moon::SKY_RADIUS;
    let clip =
        view.clip_from_view * view.world_from_view.to_matrix().inverse() * sun_world.extend(1.0);
    (clip.w > 0.0).then(|| {
        let ndc = clip.truncate().truncate() / clip.w;
        Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5)
    })
}

// Whether any part of the sun visibility box at screen UV `sun` is on screen. Off-screen taps
// count as hidden, so a chain whose box is off screen adds neither flare nor glare.
fn sun_box_on_screen(sun: Vec2) -> bool {
    let half = Vec2::splat(SUN_BOX_HALF_FRACTION);
    (sun + half).cmpgt(Vec2::ZERO).all() && (sun - half).cmplt(Vec2::ONE).all()
}

// The scene depth is read as a texture in every mode, as nameplate_final_pass.rs does for its
// manual test: a single-sample binding without MSAA (including the upscaler sub-rect case), or
// a multi-sample binding read per sample with MSAA on. Reading it needs the operator camera's
// TEXTURE_BINDING depth usage (camera.rs build_operator_camera). naga cannot emit WebGL2 depth
// texture loads; the wasm viewer loads no flare sheet, so it never builds this pipeline.
#[derive(Resource)]
struct LensFlarePassGpu {
    shader: Handle<Shader>,
    bgl: BindGroupLayoutDescriptor,
    msaa_bgl: BindGroupLayoutDescriptor,
    // One per chain drawn in a frame: a buffer write takes effect before the frame's passes run.
    uniforms: Vec<UniformBuffer<LensFlareUniform>>,
}

fn init_lens_flare_pass_gpu(mut commands: Commands, asset_server: Res<AssetServer>) {
    // The vertex stage reads the uniform and the depth, so the box fraction is computed once
    // per vertex instead of once per pixel.
    let layout = |label, depth| {
        BindGroupLayoutDescriptor::new(
            label,
            &BindGroupLayoutEntries::sequential(
                ShaderStages::VERTEX_FRAGMENT,
                (
                    uniform_buffer::<LensFlareUniform>(false),
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    depth,
                ),
            ),
        )
    };
    commands.insert_resource(LensFlarePassGpu {
        shader: asset_server.load("embedded://kuluu_render_world/lens_flare.wesl"),
        bgl: layout("lens_flare_bgl", texture_depth_2d()),
        msaa_bgl: layout("lens_flare_msaa_bgl", texture_depth_2d_multisampled()),
        uniforms: Vec::new(),
    });
}

fn lens_flare_pipeline_descriptor(
    gpu: &LensFlarePassGpu,
    format: TextureFormat,
    multisampled_depth: bool,
) -> RenderPipelineDescriptor {
    let (layout, shader_defs) = if multisampled_depth {
        (gpu.msaa_bgl.clone(), vec!["MULTISAMPLED_DEPTH".into()])
    } else {
        (gpu.bgl.clone(), Vec::new())
    };
    RenderPipelineDescriptor {
        label: Some("lens_flare".into()),
        layout: vec![layout],
        vertex: VertexState {
            shader: gpu.shader.clone(),
            entry_point: Some("vs".into()),
            shader_defs: shader_defs.clone(),
            ..Default::default()
        },
        fragment: Some(FragmentState {
            constants: Default::default(),
            shader: gpu.shader.clone(),
            entry_point: Some("fs".into()),
            shader_defs,
            // The shader writes every pixel itself: the frame where the chain adds nothing, and
            // the gamma-space sum elsewhere.
            targets: vec![Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: PrimitiveState::default(),
        depth_stencil: None,
        multisample: MultisampleState::default(),
        immediate_size: 0,
        zero_initialize_workgroup_memory: true,
    }
}

/// Core3d sub-schedule (per camera run): redraw the processed frame with the flare chain added
/// in gamma space. The reference blends the quads SRC_ALPHA + ONE into its non-sRGB target, so
/// each quad adds its stored stage output to the stored frame byte. A Bevy blend would add the
/// linear values instead and leave the flare several times too faint over a lit sky, so the
/// pass reads the frame and forms the sum itself. The same sum takes the full-screen sun glare,
/// which the reference adds to the stored frame bytes before the interface draws. Gated to the
/// primary zone view.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_lens_flare(
    view: ViewQuery<(
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
        Option<&Msaa>,
        Option<&MainPassResolutionOverride>,
    )>,
    data: Res<LensFlarePassData>,
    mut gpu: ResMut<LensFlarePassGpu>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
    mut pipe_state: Local<Option<((TextureFormat, bool), CachedRenderPipelineId)>>,
) {
    if data.chains.is_empty() {
        return;
    }
    let (ev, target, depth, msaa, resolution_override) = view.into_inner();
    let Some(operator_cam) = data.operator_cam else {
        return;
    };
    if ev.retained_view_entity.main_entity.id() != operator_cam
        || ev.retained_view_entity.subview_index != 0
    {
        return;
    }
    let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else {
        return;
    };

    let multisampled_depth = msaa.is_some_and(|m| m.samples() > 1);
    let key = (target.main_texture_format(), multisampled_depth);
    if pipe_state.is_none_or(|(k, _)| k != key) {
        let id = pipeline_cache
            .queue_render_pipeline(lens_flare_pipeline_descriptor(&gpu, key.0, key.1));
        *pipe_state = Some((key, id));
    }
    let (_, pipeline_id) = pipe_state.expect("set above");
    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id) else {
        return;
    };

    let size = target.main_texture().size();
    let depth_px_per_target_px = match resolution_override {
        Some(render) => {
            let ext = depth.texture().size();
            Vec2::new(
                render.0.x as f32 / ext.width.max(1) as f32,
                render.0.y as f32 / ext.height.max(1) as f32,
            )
        }
        None => Vec2::ONE,
    };
    // Bevy's perspective is infinite reversed-Z: view depth is near / stored depth.
    let near = ev.clip_from_view.col(3).z;
    let depth_uniform = depth_px_per_target_px
        .extend(near)
        .extend(SKY_DEPTH_DISTANCE);
    let ray_slope = Vec4::new(
        ev.clip_from_view.x_axis.x.recip(),
        ev.clip_from_view.y_axis.y.recip(),
        0.0,
        0.0,
    );
    if gpu.uniforms.len() < data.chains.len() {
        gpu.uniforms
            .resize_with(data.chains.len(), UniformBuffer::default);
    }
    let bgl = if multisampled_depth {
        gpu.msaa_bgl.clone()
    } else {
        gpu.bgl.clone()
    };
    for (chain, buffer) in data.chains.iter().zip(gpu.uniforms.iter_mut()) {
        let Some(flare_image) = images.get(chain.texture) else {
            continue;
        };
        // An off-screen body adds nothing, so its pass would only copy the frame.
        let Some(sun) = sun_screen_uv(ev, chain.direction).filter(|sun| sun_box_on_screen(*sun))
        else {
            continue;
        };
        let glare_rate = sun_glare_rate([DEFAULT_GLARE_COLOUR; 3], sun_glare_distance(sun));
        let mut uniform = chain.uniform.clone();
        uniform.sun = Vec4::new(sun.x, sun.y, size.width as f32, size.height as f32);
        uniform.glare = (glare_rate * chain.weight).extend(0.0);
        uniform.depth = depth_uniform;
        uniform.ray_slope = ray_slope;
        buffer.set(uniform);
        buffer.write_buffer(&device, &queue);
        let Some(uniform_binding) = buffer.binding() else {
            continue;
        };

        // Flip only once every input is ready: after the flip the destination must be written.
        let post_process = target.post_process_write();
        crate::nameplate_final_pass::note_main_texture_flip();
        let bind_group = device.create_bind_group(
            "lens_flare",
            &pipeline_cache.get_bind_group_layout(&bgl),
            &BindGroupEntries::sequential((
                uniform_binding,
                &flare_image.texture_view,
                &flare_image.sampler,
                post_process.source,
                depth_view,
            )),
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("lens_flare"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: post_process.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub struct LensFlarePlugin;

impl Plugin for LensFlarePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "lens_flare.wesl");
        require_zone_dats(app);
        app.init_resource::<LensFlareSheet>()
            .init_resource::<LensFlareFrame>()
            .add_systems(
                Update,
                load_lens_flare_sheet
                    .after(ZoneDatSet)
                    .after(WeatherTransitionSet),
            )
            .add_systems(
                Update,
                lens_flare_system
                    .after(load_lens_flare_sheet)
                    .after(kuluu_render_gfx::sun_moon::sun_moon_system),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<LensFlarePassData>()
                .add_systems(ExtractSchedule, extract_lens_flare)
                .add_systems(RenderStartup, init_lens_flare_pass_gpu)
                .add_systems(
                    Core3d,
                    draw_lens_flare.in_set(ProcessedFramePass::LensFlare),
                );
            configure_processed_frame_order(render_app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELBINA_ZONE_DAT: u32 = 348;
    const SHADER: &str = include_str!("lens_flare.wesl");
    const VIEWPORT_720P: Vec2 = Vec2::new(1280.0, 720.0);

    // The shader's tap grid (lens_flare.wesl sun_box_visible_fraction): each cell centre, or
    // None for a cell off screen.
    fn sun_box_taps(sun_px: Vec2, size: Vec2) -> Vec<Option<Vec2>> {
        let half = sun_box_half_px(size);
        let cell = half * 2.0 / Vec2::new(SUN_BOX_COLUMNS as f32, SUN_BOX_ROWS as f32);
        (0..SUN_BOX_ROWS)
            .flat_map(|row| (0..SUN_BOX_COLUMNS).map(move |col| (col, row)))
            .map(|(col, row)| {
                let px = sun_px - half + cell * (Vec2::new(col as f32, row as f32) + 0.5);
                (px.cmpge(Vec2::ZERO).all() && px.cmplt(size).all()).then_some(px)
            })
            .collect()
    }

    fn on_screen_fraction(sun_px: Vec2, size: Vec2) -> f32 {
        let taps = sun_box_taps(sun_px, size);
        taps.iter().flatten().count() as f32 / taps.len() as f32
    }

    // The shader's is_sky: reversed-Z depth against the eye distance threshold.
    fn is_sky(depth: f32, near: f32, ray_length: f32) -> bool {
        depth * SKY_DEPTH_DISTANCE <= near * ray_length
    }

    // The reversed-Z depth Bevy stores for a surface `distance` from the eye along a ray with
    // `ray_length` units of length per unit of view depth.
    fn stored_depth(near: f32, distance: f32, ray_length: f32) -> f32 {
        near / (distance / ray_length)
    }

    fn wgsl_literal(name: &str) -> String {
        let (_, rest) = SHADER
            .split_once(&format!("const {name}: "))
            .unwrap_or_else(|| panic!("lens_flare.wesl no longer declares `{name}`"));
        let (_, value) = rest.split_once('=').unwrap();
        value.split(';').next().unwrap().trim().to_owned()
    }

    #[test]
    fn shader_tap_grid_matches_the_rust_constants() {
        assert_eq!(
            wgsl_literal("SUN_BOX_HALF_FRACTION"),
            format!("{SUN_BOX_HALF_FRACTION:?}")
        );
        assert_eq!(
            wgsl_literal("SUN_BOX_COLUMNS"),
            format!("{SUN_BOX_COLUMNS}u")
        );
        assert_eq!(wgsl_literal("SUN_BOX_ROWS"), format!("{SUN_BOX_ROWS}u"));
    }

    #[test]
    fn tap_grid_covers_the_box_at_cell_centres() {
        let sun = VIEWPORT_720P / 2.0;
        let taps: Vec<Vec2> = sun_box_taps(sun, VIEWPORT_720P)
            .into_iter()
            .map(|t| t.expect("a centred box is fully on screen"))
            .collect();
        assert_eq!(taps.len(), 16 * 9);
        // 80x45 px at 720 rows: 5 px cells, first and last centres 2.5 px inside the edges.
        assert_eq!(taps[0], sun - Vec2::new(37.5, 20.0));
        assert_eq!(taps[taps.len() - 1], sun + Vec2::new(37.5, 20.0));
        // The box scales with each viewport axis: 1024x768 gives 64x48 px.
        let xga = Vec2::new(1024.0, 768.0);
        let first = sun_box_taps(xga / 2.0, xga)[0].unwrap();
        assert!((first - (xga / 2.0 - Vec2::new(30.0, 64.0 / 3.0))).length() < 1e-3);
    }

    #[test]
    fn off_screen_taps_count_as_hidden() {
        assert_eq!(on_screen_fraction(VIEWPORT_720P / 2.0, VIEWPORT_720P), 1.0);
        // Sun 14.5 px below the top edge: the box spans y -8..37, so 7 of 9 rows are on screen.
        let top = on_screen_fraction(Vec2::new(640.0, 14.5), VIEWPORT_720P);
        assert_eq!(top, 7.0 / 9.0);
        // Past the right edge by a quarter box: 12 of 16 columns.
        let right = on_screen_fraction(Vec2::new(1280.0 - 20.0, 360.0), VIEWPORT_720P);
        assert_eq!(right, 12.0 / 16.0);
        // In a corner the row and column shares multiply.
        let corner = on_screen_fraction(Vec2::new(1260.0, 14.5), VIEWPORT_720P);
        assert_eq!(corner, 12.0 / 16.0 * 7.0 / 9.0);
        assert_eq!(
            on_screen_fraction(Vec2::new(-50.0, 360.0), VIEWPORT_720P),
            0.0
        );
    }

    #[test]
    fn a_skipped_sun_box_has_no_tap_on_screen() {
        for (sun, on_screen) in [
            (Vec2::new(0.5, 0.5), true),
            (Vec2::new(-0.03, 0.5), true),
            (Vec2::new(-0.04, 0.5), false),
            (Vec2::new(1.04, 0.5), false),
            (Vec2::new(0.5, -5.0), false),
        ] {
            assert_eq!(sun_box_on_screen(sun), on_screen, "{sun}");
        }
        for x in -40..=140 {
            for y in -40..=140 {
                let sun = Vec2::new(x as f32, y as f32) / 100.0;
                if !sun_box_on_screen(sun) {
                    let visible = on_screen_fraction(sun * VIEWPORT_720P, VIEWPORT_720P);
                    assert_eq!(visible, 0.0, "{sun}");
                }
            }
        }
    }

    #[test]
    fn sky_layers_do_not_occlude_but_world_geometry_does() {
        use kuluu_render_gfx::skybox::SKYBOX_RADIUS;
        use kuluu_render_gfx::sun_moon::{SKY_RADIUS, SUN_DISC_RADIUS};
        const NEAR: f32 = 0.1;
        // Centre and box-corner rays at a 60 degree vertical field of view.
        for ray_length in [1.0, 1.05] {
            let depth = |distance| stored_depth(NEAR, distance, ray_length);
            assert!(is_sky(0.0, NEAR, ray_length), "cleared depth");
            assert!(is_sky(depth(SKYBOX_RADIUS), NEAR, ray_length), "dome");
            assert!(
                is_sky(depth(SKY_RADIUS - SUN_DISC_RADIUS), NEAR, ray_length),
                "sun disc near surface"
            );
            assert!(!is_sky(depth(2000.0), NEAR, ray_length), "far terrain");
            assert!(!is_sky(depth(5.0), NEAR, ray_length), "character");
        }
    }

    fn default_glare(sun: Vec2, visible: f32) -> u8 {
        let rate = sun_glare_rate([DEFAULT_GLARE_COLOUR; 3], sun_glare_distance(sun));
        sun_glare_level(rate.x, sun_box_count(visible))
    }

    #[test]
    fn glare_is_sixteen_levels_with_a_centred_unhidden_sun() {
        assert_eq!(sun_glare_distance(Vec2::splat(0.5)), 0.0);
        assert_eq!(sun_box_count(1.0), FULL_SUN_COUNT);
        assert_eq!(default_glare(Vec2::splat(0.5), 1.0), 16);
        // A full 0xFF colour gives 31 levels.
        let full = sun_glare_rate([0xFF; 3], 0.0);
        assert_eq!(sun_glare_level(full.x, FULL_SUN_COUNT), 31);
        // Half the box hidden halves the glare.
        assert_eq!(default_glare(Vec2::splat(0.5), 0.5), 8);
    }

    #[test]
    fn glare_at_the_reisenjima_pose_is_ten_levels() {
        // The w164 frame's sun at (589.2, 188.3) on 1280x720: r = 0.484. The reference
        // measured 11 there; the rule with the default colour truncates 10.84 to 10.
        let sun = Vec2::new(589.2 / 1280.0, 188.3 / 720.0);
        assert!((sun_glare_distance(sun) - 0.484).abs() < 0.001);
        assert_eq!(default_glare(sun, 1.0), 10);
    }

    #[test]
    fn glare_is_zero_with_the_sun_off_screen_or_hidden() {
        // A sun past the screen edge has no box taps on screen, so its count is 0.
        let off = Vec2::new(-50.0, 360.0);
        let visible = on_screen_fraction(off, VIEWPORT_720P);
        assert_eq!(sun_box_count(visible), 0);
        assert_eq!(default_glare(off / VIEWPORT_720P, visible), 0);
        assert_eq!(default_glare(Vec2::splat(0.5), 0.0), 0);
        // The falloff reaches 0 at r = 1.5, inside the screen corners.
        assert_eq!(default_glare(Vec2::new(0.5 + 0.75, 0.5), 1.0), 0);
    }

    #[test]
    fn two_sets_split_the_flare_between_their_shares() {
        let shares = flare_set_shares([(*b"clod", 0.25), (*b"fine", 0.75)].into_iter(), |w| w);
        assert_eq!(shares, vec![(*b"clod", 0.25), (*b"fine", 0.75)]);
    }

    #[test]
    fn a_newer_weather_reading_the_same_set_replaces_the_older_share() {
        // A zone without weat/rain reads suny for it.
        let resolve = |w| if w == *b"rain" { *b"suny" } else { w };
        let shares = flare_set_shares([(*b"rain", 0.25), (*b"suny", 0.75)].into_iter(), resolve);
        assert_eq!(shares, vec![(*b"suny", 0.25)]);
    }

    #[test]
    fn visible_count_steps_by_four() {
        assert_eq!(sun_box_count(0.0), 0);
        assert_eq!(sun_box_count(1.0 / 144.0), 0);
        assert_eq!(sun_box_count(3.0 / 144.0), 4);
        assert_eq!(sun_box_count(143.0 / 144.0), 252);
        assert_eq!(sun_box_count(2.0), FULL_SUN_COUNT);
    }

    #[test]
    fn real_dat_selbina_flare_sheet_follows_the_weather() {
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(SELBINA_ZONE_DAT) else {
            return;
        };
        let sheet = |weather: &[u8; 4]| {
            super::weather_lens_flare_sheet(&bytes, *weather, super::CelestialBody::Sun)
                .map(|(sheet, _)| sheet)
                .unwrap_or_else(|| panic!("{} has no flare", String::from_utf8_lossy(weather)))
        };
        assert_eq!(sheet(b"fine").mesh_count, 18, "fine/lf02");
        assert_eq!(sheet(b"clod").mesh_count, 26, "clod/lf03");
        // mist/lf03 authors its own 2800-byte lf03, but clod's precedes it in file order.
        assert_eq!(sheet(b"mist").mesh_count, 26, "clod/lf03 for mist");
        // The reference's sunny frame drew 108 vertices: lf01's 17 meshes author 18 quads,
        // because mesh 15 stacks two quads with mirrored texture coordinates.
        let suny = sheet(b"suny");
        assert_eq!(suny.mesh_count, 17, "suny/lf01");
        assert_eq!(suny.quads.len(), 18);
        let (upper, lower) = (&suny.quads[15], &suny.quads[16]);
        assert_eq!(upper.offset, lower.offset);
        assert_eq!((upper.uv.u0, upper.uv.u1), (lower.uv.u1, lower.uv.u0));
        // The moon halo `molf` also links a 0x39 sheet in weat/fine; it must not win the sun's.
        let (_, generator) =
            super::weather_lens_flare_sheet(&bytes, *b"fine", super::CelestialBody::Sun).unwrap();
        assert_eq!(&generator.sheet_id, b"lf02");
        assert_eq!(
            generator.texture_factor,
            [128.0 / 255.0; 4],
            "TFACTOR 0x80808080"
        );
        // The reference's moon halo draw is two 640x360 quads at 1280x720, on the moon.
        let (halo, generator) =
            super::weather_lens_flare_sheet(&bytes, *b"fine", super::CelestialBody::Moon).unwrap();
        assert_eq!(&generator.sheet_id, b"molf");
        assert_eq!(halo.quads.len(), 2);
        // Only the phases around full give the halo any alpha.
        let phases = generator.moon_phase_color.expect("kas1 has a 0x4F table");
        let lit: Vec<usize> = (0..phases.len()).filter(|&i| phases[i][3] > 0.0).collect();
        assert_eq!(lit, [5, 6, 7]);
        let modulation = super::FlareModulation {
            moon_phase: Some(phases),
            ..Default::default()
        };
        let authored = Vec4::from_array(generator.texture_factor);
        assert_eq!(modulation.apply(authored, 0, 0.75, 0.0).w, 0.0, "half moon");
        assert!(modulation.apply(authored, 0, 0.0, 0.0).w > 0.0, "full moon");
        let track = generator.tod_alpha_track.expect("kas1 arms an alpha track");
        assert!(
            super::weather_flare_alpha_track(&bytes, *b"fine", track).is_some(),
            "the track resolves in weat/fine"
        );
    }

    // The bodies `lens_flare_system` flares with the sun `altitude_deg` above the horizon, in a
    // zone whose set ships a chain for each body.
    fn flaring_bodies(altitude_deg: f32) -> Vec<(CelestialBody, Vec3)> {
        flaring_bodies_with(altitude_deg, None)
    }

    fn flaring_bodies_with(
        altitude_deg: f32,
        pinned: Option<kuluu_render_gfx::sun_moon::SkyFxOverride>,
    ) -> Vec<(CelestialBody, Vec3)> {
        let altitude = altitude_deg.to_radians();
        let chain = FlareChain {
            elements: vec![FlareElement {
                offset: 0.0,
                centre: Vec2::ZERO,
                half: Vec2::ONE,
                frame_uv: Vec4::ONE,
                color: Vec4::ONE,
            }],
            ..default()
        };
        let mut app = App::new();
        if let Some(pinned) = pinned {
            app.insert_resource(pinned);
        }
        app.insert_resource(VanaSky {
            sun_altitude: altitude,
            sun_direction: Vec3::new(-altitude.cos(), altitude.sin(), 0.0),
            ..default()
        })
        .insert_resource(LensFlareSheet {
            sets: vec![FlareSet {
                weather: ffxi_dat::weather::WEATHER_TYPE_FALLBACK,
                sun: chain.clone(),
                moon: chain,
            }],
        })
        .init_resource::<kuluu_render_core::vana_time::VanaClock>()
        .init_resource::<WeatherTransition>()
        .init_resource::<kuluu_render_gfx::weather::ZoneWeather>()
        .init_resource::<LensFlareFrame>()
        .add_systems(Update, lens_flare_system);
        app.update();
        app.world()
            .resource::<LensFlareFrame>()
            .0
            .iter()
            .map(|f| (f.body, f.direction))
            .collect()
    }

    #[test]
    fn the_sheet_loads_when_the_zone_dat_lands_late() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut app = app_awaiting_a_dat();
        app.init_resource::<kuluu_render_gfx::weather::ZoneWeather>()
            .init_resource::<WeatherTransition>()
            .init_resource::<LensFlareSheet>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, load_lens_flare_sheet.after(ZoneDatSet));
        app.update();
        let sets = |app: &App| app.world().resource::<LensFlareSheet>().sets.len();
        assert_eq!(sets(&app), 0);
        land_empty_dat(&mut app);
        assert_eq!(sets(&app), 1);
    }

    // The reference has no altitude test on the flare: what hides it is its visibility box
    // (docs/sun-flare-below-horizon-paired-implement-084c-w383-20261225.json).
    #[test]
    fn the_flare_does_not_depend_on_the_sun_altitude() {
        for altitude in [2.0, 0.0, -2.0, -10.0] {
            let bodies = flaring_bodies(altitude);
            let sun = bodies.iter().find(|f| f.0 == CelestialBody::Sun);
            let moon = bodies.iter().find(|f| f.0 == CelestialBody::Moon);
            let (Some(sun), Some(moon)) = (sun, moon) else {
                panic!("sun at {altitude} degrees: {bodies:?}");
            };
            assert_eq!(moon.1, -sun.1, "each chain is drawn toward its own body");
        }
    }

    // Selbina's sea horizon at 1280x720, with the sea line at row 120: the sun's screen row at
    // altitudes -0.37, -1.54, -1.87 and -2.27 degrees, and the share of its box above the sea.
    // The reference flare faded over these and was gone at the last one
    // (docs/sun-flare-below-horizon-paired-implement-084c-w383-20261225.json).
    #[test]
    fn the_sun_box_above_the_sea_follows_the_measured_fade() {
        const SEA_ROW: f32 = 120.0;
        for (sun_row, visible) in [(118.7, 0.53), (133.9, 0.19), (138.1, 0.10), (143.2, 0.0)] {
            let taps = sun_box_taps(Vec2::new(640.0, sun_row), VIEWPORT_720P);
            let above = taps.iter().flatten().filter(|p| p.y < SEA_ROW).count();
            let share = above as f32 / taps.len() as f32;
            assert!(
                (share - visible).abs() <= 0.5 / SUN_BOX_ROWS as f32,
                "sun row {sun_row}: {share} against {visible}"
            );
        }
    }

    #[test]
    fn a_body_switched_off_by_the_sky_override_does_not_flare() {
        for (sun, moon, expected) in [
            (true, false, vec![CelestialBody::Moon]),
            (false, true, vec![CelestialBody::Sun]),
        ] {
            let pinned = kuluu_render_gfx::sun_moon::SkyFxOverride {
                sun,
                moon,
                ..default()
            };
            let bodies: Vec<_> = flaring_bodies_with(30.0, Some(pinned))
                .into_iter()
                .map(|f| f.0)
                .collect();
            assert_eq!(bodies, expected);
        }
    }
}
