use bevy::asset::{embedded_asset, AssetServer};
use bevy::core_pipeline::{upscaling::upscaling, Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    binding_types::{sampler, texture_2d, uniform_buffer},
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, FragmentState, MultisampleState, Operations, PipelineCache,
    PrimitiveState, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
    SamplerBindingType, ShaderStages, ShaderType, TextureFormat, TextureSampleType, UniformBuffer,
    VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{Extract, RenderApp, RenderStartup};

use crate::sun_moon::VanaSky;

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
    // the flare cannot lag the camera; z = viewport aspect; w = sun visibility [0,1].
    pub sun: Vec4,

    /// The stage-1 TEXTUREFACTOR F: the 0x39 generator's sec2 0x16 colour, byte/255. Only its
    /// alpha enters the observed chain. The reference also fades the flare's vertex alpha
    /// toward dusk (Selbina suny quad 0: 0x50 until about 15:45, 0x01 by 17:00); that fade's
    /// source is unresolved and Kuluu does not apply it.
    pub texture_factor: Vec4,

    // x = element count, yzw unused.
    pub flare_params: Vec4,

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
            texture_factor: Vec4::ONE,
            flare_params: Vec4::ZERO,
            offsets: [Vec4::ZERO; MAX_FLARE_ELEMENTS],
            centre: [Vec4::ZERO; MAX_FLARE_ELEMENTS],
            frame_uv: [Vec4::new(0.0, 0.0, 1.0, 1.0); MAX_FLARE_ELEMENTS],
            element_color: [Vec4::ONE; MAX_FLARE_ELEMENTS],
        }
    }
}

// The reference scales the flare by the depth-tested fraction of an 80x45 pixel box centred on
// the sun, sized for a 720-pixel-tall viewport and scaled with the viewport height. The pass
// applies the box's on-screen share (lens_flare.wesl SUN_BOX_HALF_PX); the occlusion share comes
// from SunOcclusion.
pub const SUN_BOX_HALF_PX: Vec2 = Vec2::new(40.0, 22.5);
pub const SUN_BOX_REFERENCE_HEIGHT_PX: f32 = 720.0;

// Unoccluded share of the on-screen part of the sun box, written by a client-side raycast
// against the zone collision BVH plus the drawn actors' pose-tracked Aabbs
// (kuluu sun_occlusion.rs). Consumers without those (wasm viewer, headless
// example) keep the default: fully visible.
#[derive(Resource, Clone, Copy, Debug)]
pub struct SunOcclusion {
    pub visibility: f32,
}

impl Default for SunOcclusion {
    fn default() -> Self {
        Self { visibility: 1.0 }
    }
}

// The active weather's lf0x chain: its drawable quads, generator TEXTUREFACTOR and texture.
// Empty where the zone ships no lens-flare sheet, which is where retail draws no flare at all.
#[derive(Resource, Default, Clone)]
pub struct LensFlareSheet {
    elements: Vec<FlareElement>,
    texture_factor: Vec4,
    texture: Option<Handle<Image>>,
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

// This frame's flare inputs: the world-space sun direction and its visibility, or None while
// the flare is gated off (sun down, fully occluded, or no chain loaded).
#[derive(Resource, Default, Clone, Copy)]
pub struct LensFlareFrame(Option<(Vec3, f32)>);

pub fn lens_flare_system(
    sky: Res<VanaSky>,
    sheet: Res<LensFlareSheet>,
    occlusion: Res<SunOcclusion>,
    mut frame: ResMut<LensFlareFrame>,
) {
    let sun_up = sky.sun_altitude > 0.0;
    let drawn = sun_up && occlusion.visibility > 0.0 && !sheet.elements.is_empty();
    frame.0 = drawn.then(|| {
        (
            crate::sun_moon::sun_direction(sky.hour),
            occlusion.visibility,
        )
    });
}

/// Each weather ships its own flare chain under `weat/<weather>/lf0x`: Selbina has six, from
/// suny/lf01 (17 meshes) to clod/lf03 (26). The reference's sunny-weather frame draws exactly
/// the 18 authored quads of suny/lf01, so the chain comes from the Sun-attached 0x39 generator
/// in the active weather's directory, with the sheet and texture it links from that directory.
fn weather_lens_flare_sheet(
    dat_bytes: &[u8],
    weather: ffxi_dat::weather::WeatherTypeId,
) -> Option<(
    ffxi_dat::sprite_sheet::LensFlareSheet,
    ffxi_dat::particle_gen::LensFlareGeneratorDef,
)> {
    use ffxi_dat::particle_gen::LensFlareGeneratorDef;

    let tree = ffxi_dat::chunk::walk_tree(dat_bytes);
    let dir = ffxi_dat::weather::find_weat_type(&tree, weather)?;
    let scope = &dat_bytes[dir.byte_span()];
    let generator = ffxi_dat::chunk::walk(scope)
        .filter_map(Result::ok)
        .filter(|c| ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator))
        .filter_map(|c| LensFlareGeneratorDef::parse(c.data).ok().flatten())
        .find(|g| g.attach_type == ffxi_dat::particle_gen::AttachType::Sun)?;
    let sheet = ffxi_dat::sprite_sheet::extract_lens_flare_sheet(scope, generator.sheet_id)?;
    Some((sheet, generator))
}

// Load the zone's lf0x lens-flare sprite sheet (per-quad anchors, extents, UV frames and
// colours, plus its texture) from the zone DAT, mirroring moon_material::load_moon_sprite_sheet.
fn load_lens_flare_sheet(
    scene_state: Res<crate::snapshot::SceneState>,
    zone_weather: Res<crate::weather::ZoneWeather>,
    dat_root: Option<Res<crate::moon_material::MoonDatRoot>>,
    mut sheet_res: ResMut<LensFlareSheet>,
    mut images: ResMut<Assets<Image>>,
    mut loaded: Local<Option<(Option<u32>, ffxi_dat::weather::WeatherTypeId)>>,
) {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::ImageSampler;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    let current = crate::snapshot::effective_zone_file_id(&scene_state.snapshot);
    let weather = zone_weather
        .active_weather_type()
        .unwrap_or(ffxi_dat::weather::WEATHER_TYPE_FALLBACK);
    if *loaded == Some((current, weather)) {
        return;
    }
    let Some(dat_root) = dat_root.and_then(|r| r.0.clone()) else {
        return;
    };
    *loaded = Some((current, weather));

    let sheet = current
        .and_then(|file_id| dat_root.resolve(file_id).ok())
        .and_then(|loc| std::fs::read(loc.path_under(&dat_root)).ok())
        .and_then(|bytes| weather_lens_flare_sheet(&bytes, weather));

    let Some((sheet, generator)) = sheet else {
        *sheet_res = LensFlareSheet::default();
        return;
    };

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
        "lens flare: loaded weather lf0x sheet"
    );

    *sheet_res = LensFlareSheet {
        elements,
        texture_factor: Vec4::from_array(generator.texture_factor),
        texture: Some(images.add(image)),
    };
}

// Render-world snapshot of the chain and this frame's sun, taken in ExtractSchedule.
#[derive(Resource, Default)]
struct LensFlarePassData {
    uniform: LensFlareUniform,
    texture: Option<AssetId<Image>>,
    sun_dir: Option<Vec3>,
    // The operator camera's main-world entity — only its primary view carries the flare.
    operator_cam: Option<Entity>,
}

fn extract_lens_flare(
    mut data: ResMut<LensFlarePassData>,
    sheet: Extract<Res<LensFlareSheet>>,
    frame: Extract<Res<LensFlareFrame>>,
    operator_cameras: Extract<Query<Entity, With<crate::camera::OperatorCamera>>>,
) {
    data.operator_cam = operator_cameras.iter().next();
    data.sun_dir = frame.0.map(|(dir, _)| dir);
    data.texture = sheet.texture.as_ref().map(Handle::id);
    let u = &mut data.uniform;
    u.sun.w = frame.0.map_or(0.0, |(_, visibility)| visibility);
    u.texture_factor = sheet.texture_factor;
    u.flare_params.x = sheet.elements.len() as f32;
    for (i, e) in sheet.elements.iter().enumerate() {
        u.offsets[i] = Vec4::new(e.offset, e.half.x, e.half.y, 0.0);
        u.centre[i] = e.centre.extend(0.0).extend(0.0);
        u.frame_uv[i] = e.frame_uv;
        u.element_color[i] = e.color;
    }
}

// The sun's screen position in UV (y down) for one view, or None when it lies behind the eye.
// The world point sits at the skybox radius so the flare lands on the drawn sun disc.
fn sun_screen_uv(view: &ExtractedView, sun_dir: Vec3) -> Option<Vec2> {
    let eye = view.world_from_view.translation();
    let sun_world = eye + sun_dir * crate::sun_moon::SKY_RADIUS;
    let clip =
        view.clip_from_view * view.world_from_view.to_matrix().inverse() * sun_world.extend(1.0);
    (clip.w > 0.0).then(|| {
        let ndc = clip.truncate().truncate() / clip.w;
        Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5)
    })
}

#[derive(Resource)]
struct LensFlarePassGpu {
    shader: Handle<Shader>,
    bgl: BindGroupLayoutDescriptor,
    uniform: UniformBuffer<LensFlareUniform>,
}

fn init_lens_flare_pass_gpu(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(LensFlarePassGpu {
        shader: asset_server.load("embedded://kuluu_render/lens_flare.wesl"),
        bgl: BindGroupLayoutDescriptor::new(
            "lens_flare_bgl",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<LensFlareUniform>(false),
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                    texture_2d(TextureSampleType::Float { filterable: false }),
                ),
            ),
        ),
        uniform: UniformBuffer::default(),
    });
}

fn lens_flare_pipeline_descriptor(
    gpu: &LensFlarePassGpu,
    format: TextureFormat,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some("lens_flare".into()),
        layout: vec![gpu.bgl.clone()],
        vertex: VertexState {
            shader: gpu.shader.clone(),
            entry_point: Some("vs".into()),
            ..Default::default()
        },
        fragment: Some(FragmentState {
            constants: Default::default(),
            shader: gpu.shader.clone(),
            entry_point: Some("fs".into()),
            shader_defs: Vec::new(),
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
/// pass reads the frame and forms the sum itself. Gated to the operator camera's primary view.
#[allow(clippy::too_many_arguments)]
fn draw_lens_flare(
    view: ViewQuery<(&ExtractedView, &ViewTarget)>,
    data: Res<LensFlarePassData>,
    mut gpu: ResMut<LensFlarePassGpu>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
    mut pipe_state: Local<Option<(TextureFormat, CachedRenderPipelineId)>>,
) {
    let (Some(sun_dir), Some(texture)) = (data.sun_dir, data.texture) else {
        return;
    };
    let (ev, target) = view.into_inner();
    let Some(operator_cam) = data.operator_cam else {
        return;
    };
    if ev.retained_view_entity.main_entity.id() != operator_cam
        || ev.retained_view_entity.subview_index != 0
    {
        return;
    }
    let Some(sun) = sun_screen_uv(ev, sun_dir) else {
        return;
    };
    let Some(flare_image) = images.get(texture) else {
        return;
    };

    let format = target.main_texture_format();
    if pipe_state.is_none_or(|(f, _)| f != format) {
        let id = pipeline_cache.queue_render_pipeline(lens_flare_pipeline_descriptor(&gpu, format));
        *pipe_state = Some((format, id));
    }
    let (_, pipeline_id) = pipe_state.expect("set above");
    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id) else {
        return;
    };

    let size = target.main_texture().size();
    let mut uniform = data.uniform.clone();
    uniform.sun.x = sun.x;
    uniform.sun.y = sun.y;
    uniform.sun.z = size.width as f32 / size.height.max(1) as f32;
    gpu.uniform.set(uniform);
    gpu.uniform.write_buffer(&device, &queue);
    let Some(uniform_binding) = gpu.uniform.binding() else {
        return;
    };

    // Flip only once every input is ready: after the flip the destination must be written.
    let post_process = target.post_process_write();
    let bind_group = device.create_bind_group(
        "lens_flare",
        &pipeline_cache.get_bind_group_layout(&gpu.bgl),
        &BindGroupEntries::sequential((
            uniform_binding,
            &flare_image.texture_view,
            &flare_image.sampler,
            post_process.source,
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

pub struct LensFlarePlugin;

impl Plugin for LensFlarePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "lens_flare.wesl");
        app.init_resource::<LensFlareSheet>()
            .init_resource::<LensFlareFrame>()
            .init_resource::<SunOcclusion>()
            .add_systems(Update, load_lens_flare_sheet)
            .add_systems(
                Update,
                lens_flare_system
                    .after(load_lens_flare_sheet)
                    .after(crate::sun_moon::sun_moon_system),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<LensFlarePassData>()
                .add_systems(ExtractSchedule, extract_lens_flare)
                .add_systems(RenderStartup, init_lens_flare_pass_gpu)
                .add_systems(
                    Core3d,
                    draw_lens_flare
                        .after(Core3dSystems::PostProcess)
                        .before(bevy::ui_render::ui_pass)
                        .before(crate::byte_space_ui::ByteSpaceUiPassSet)
                        .before(upscaling),
                );
        }
    }
}

#[cfg(test)]
mod tests {
    const SELBINA_ZONE_DAT: u32 = 348;

    #[test]
    fn real_dat_selbina_flare_sheet_follows_the_weather() {
        let Some(bytes) = crate::weather_particles::tests::zone_dat(SELBINA_ZONE_DAT) else {
            return;
        };
        let sheet = |weather: &[u8; 4]| {
            super::weather_lens_flare_sheet(&bytes, *weather)
                .map(|(sheet, _)| sheet)
                .unwrap_or_else(|| panic!("{} has no flare", String::from_utf8_lossy(weather)))
        };
        assert_eq!(sheet(b"fine").mesh_count, 18, "fine/lf02");
        assert_eq!(sheet(b"clod").mesh_count, 26, "clod/lf03");
        // The reference's sunny frame drew 108 vertices: lf01's 17 meshes author 18 quads,
        // because mesh 15 stacks two quads with mirrored texture coordinates.
        let suny = sheet(b"suny");
        assert_eq!(suny.mesh_count, 17, "suny/lf01");
        assert_eq!(suny.quads.len(), 18);
        let (upper, lower) = (&suny.quads[15], &suny.quads[16]);
        assert_eq!(upper.offset, lower.offset);
        assert_eq!((upper.uv.u0, upper.uv.u1), (lower.uv.u1, lower.uv.u0));
        // The moon halo `molf` also links a 0x39 sheet in weat/fine; it must not win.
        let (_, generator) = super::weather_lens_flare_sheet(&bytes, *b"fine").unwrap();
        assert_eq!(&generator.sheet_id, b"lf02");
        assert_eq!(
            generator.texture_factor,
            [128.0 / 255.0; 4],
            "TFACTOR 0x80808080"
        );
    }
}
