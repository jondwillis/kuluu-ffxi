#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
use std::task::Poll;

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::generator::{CloudGeneratorDef, Generator};
use ffxi_dat::mmb::{self, parse_models};
use ffxi_dat::particle_gen::{
    d3m_halves_untextured_alpha, d3m_tfactor_alpha, AttachType, KeyFrameTrack, ParticleBlend,
    ParticleGeneratorDef,
};
use ffxi_dat::texture::decode_texture;
use ffxi_dat::weather::{weather_type_id_or_default, WeatSet, WeatherTypeId};
use ffxi_dat::ChunkKind;

use kuluu_render_core::components::InGameEntity;
use kuluu_render_gfx::ffxi_zone_material::{zone_fog_flag, FfxiZoneMaterial, SkyCanopyChain};
use kuluu_render_gfx::weather_transition::{SetShare, WeatherTransition, WeatherTransitionSet};
use kuluu_render_gfx::zone_dat::{require_zone_dats, MainThreadWork, ZoneDatSet, ZoneDats};
// The reference adds the UV velocity once per 1/60 s of frame time (docs/cloud-uv-scroll-time-base-research-20261203.md).
use crate::scheduler_runtime::ROUTINE_FPS;
use kuluu_render_gfx::zone_texture::decoded_canopy_texture_to_image;

// research/xim EnvironmentManager.kt updateWeatherEffects reads weat/<type>/.
// The persistent camera-follow sky sheets are drawn here (see `is_sky_sheet`); the sun
// (sun1, attach=0xE) is the single additive SunDisc in sun_moon.rs, so it shines through
// these clouds rather than being a second, opaque blend mesh fighting it.

// The authored 0x0F canopy scale (research/xim ParticleGeneratorParser.kt) varies per
// zone/weather and often leaves the canopy rim nearer than the terrain, so the blended
// (non-depth-writing) cloud sheet drapes over zone geometry farther out than the rim.
// Push the rim to just inside the gradient sky dome so all terrain — which fits within
// that dome — is nearer and depth-occludes the clouds (the "sky is the farthest thing"
// rule). Derived from SKYBOX_RADIUS so this can't drift outside the dome it must sit
// under — a rim past the dome is bug kuluu-g64c.
//
// Fixed, not frustum-derived: layer_placement only ever pushes the canopy OUT, so a rim that
// shrinks with the draw distance stops pushing at all and leaves the sheet at its
// authored scale, sitting on the camera with one texture tile filling the whole sky.
const CLOUD_RIM_MARGIN: f32 = 100.0;
pub const CLOUD_MIN_RIM: f32 = kuluu_render_gfx::skybox::SKYBOX_RADIUS - CLOUD_RIM_MARGIN;

// The weat/<type>/ camera-follow canopy generators this module always renders.
// dat_mzb's generator-water path rejects ALL camera-follow sky generators
// structurally (follow_camera config bit), so this list is not a shared exclusion
// contract. Other persistent camera-follow sheets (`~4cl`, Mount Zhayolm's `set1`)
// are drawn here too when their flags pass `is_sky_sheet`.
pub(crate) const CLOUD_CANOPY_GENERATOR_NAMES: [[u8; 4]; 2] = [*b"cld1", *b"cld2"];

#[derive(Component)]
pub struct CloudMesh;

// research/xim ParticleUpdaters.kt ClockValueUpdater: the cloud/sun mesh RGB
// (kcr1/kcg1/kcb1, ksr1/ksg1/ksb1) and alpha multiplier are 0x19 keyframe curves
// sampled at the Vana full-day fraction. White / unit-alpha defaults are no-ops.
// A channel without a track keeps the generator's initial colour. Mount Zhayolm's `bkc2`
// sheet has no track and an initial colour of (4, 6, 8); the reference sky under it is dark.
#[derive(Clone)]
struct CloudColorTracks {
    r: Option<KeyFrameTrack>,
    g: Option<KeyFrameTrack>,
    b: Option<KeyFrameTrack>,
    alpha: Option<KeyFrameTrack>,
    init_rgb: Vec3,
}

impl Default for CloudColorTracks {
    fn default() -> Self {
        Self {
            r: None,
            g: None,
            b: None,
            alpha: None,
            init_rgb: Vec3::ONE,
        }
    }
}

impl CloudColorTracks {
    fn sample(&self, day_fraction: f32) -> Vec4 {
        let channel = |track: &Option<KeyFrameTrack>, init: f32| {
            track.as_ref().map_or(init, |t| t.sample(day_fraction))
        };
        Vec4::new(
            channel(&self.r, self.init_rgb.x),
            channel(&self.g, self.init_rgb.y),
            channel(&self.b, self.init_rgb.z),
            channel(&self.alpha, 1.0),
        )
    }
}

#[derive(Component)]
struct CloudLayer {
    /// The weat/<type> container this layer came from. Its alpha follows that
    /// container's share of the [`WeatherTransition`].
    set: WeatherTypeId,
    /// The authored placement that [`layer_placement`] pushes out each frame.
    placement: CloudPlacement,
    /// The generator's initial colour alpha, which the reference keeps as the
    /// TEXTUREFACTOR alpha all day (`clod` 0x4E).
    tfactor_alpha: f32,
    /// The blend byte of a generator sheet whose D3m lists no material.
    untextured_d3m: Option<u8>,
    // research/xim TextureCoordinateUpdater: per-frame UV-translate wind velocity.
    uv_scroll: Vec2,
    /// The generator's 0x09 rotation and 0x0B spin (radians per 60 Hz frame).
    turn: SheetTurn,
    /// `Time::elapsed_secs` when the layer spawned or its set last restarted; the spin
    /// phase starts there. The UV scroll runs on the global clock and does not restart.
    spawned_at: f32,
    tracks: CloudColorTracks,
    /// The generator id, which the diagnostic draw filter matches.
    name: [u8; 4],
    /// A `weat/<type>/star` generator, which the sky box's stars checkbox hides.
    star: bool,
}

/// A sky sheet's rotation: the DAT start angles, their per-frame spin and their order.
///
/// The reference turns a sheet like any other element. Ru'Aun Gardens' `cld1` starts half a
/// turn about X, so its dome hangs below the camera as the cloud sea.
#[derive(Clone, Copy, Default)]
struct SheetTurn {
    start: Vec3,
    per_frame: Vec3,
    zyx: bool,
}

impl SheetTurn {
    fn from_stages(stages: &ParticleGeneratorDef) -> Self {
        Self {
            start: Vec3::from_array(stages.init_rotation),
            per_frame: stages.spin().map_or(Vec3::ZERO, Vec3::from_array),
            zyx: stages.euler_zyx,
        }
    }

    /// The angles `secs` after the layer spawned.
    fn at(self, secs: f32) -> Vec3 {
        self.start + self.per_frame * secs * ROUTINE_FPS
    }

    fn rotation(self, secs: f32) -> Quat {
        let a = self.at(secs);
        ffxi_to_bevy_basis() * crate::particle_sim::euler_in_order(self.zyx, a.x, a.y, a.z)
    }
}

// Mesh + material handles + placement extracted for one weat/<type>/ cloud or sun
// generator. Spawned as CloudMesh entities; tracked so a zone/weather change can
// despawn and rebuild them (zone change keeps AppPhase::InGame, so the OnExit
// teardown never runs — see MEMORY zone-change-not-clean-lifecycle).
struct CloudLayerBuild {
    name: [u8; 4],
    star: bool,
    mesh: Handle<Mesh>,
    material: Handle<FfxiZoneMaterial>,
    placement: CloudPlacement,
    tfactor_alpha: f32,
    untextured_d3m: Option<u8>,
    uv_scroll: Vec2,
    turn: SheetTurn,
    tracks: CloudColorTracks,
}

// The canopy sets of every weather the transition still draws. A weather change keeps the
// outgoing set alive beside the incoming one; a zone DAT change replaces them all at once.
#[derive(Resource, Default)]
struct ZoneCloudState {
    // The zone DAT the spawned sets came from.
    file_id: Option<u32>,
    // Requested weather tag -> the weat/<type> container it resolved to, `None` when the
    // DAT has no container for it or could not be read.
    resolved: HashMap<WeatherTypeId, Option<WeatherTypeId>>,
    // Resolved container -> its spawned layer entities (empty when it authors no canopy).
    sets: HashMap<WeatherTypeId, Vec<Entity>>,
    // Resolved container -> the newest weather object that reads it.
    objects: HashMap<WeatherTypeId, u32>,
}

impl ZoneCloudState {
    /// The share of the sky each spawned container holds: the weight of the newest
    /// requested weather that resolves to it.
    fn set_shares(&self, transition: &WeatherTransition) -> HashMap<WeatherTypeId, SetShare> {
        transition.set_shares(|weather| self.resolved.get(&weather).copied().flatten())
    }

    /// Records the newest weather object of each set, and returns the sets that a newer
    /// object took over since the last call.
    fn take_restarts(&mut self, transition: &WeatherTransition) -> Vec<WeatherTypeId> {
        self.set_shares(transition)
            .into_iter()
            .filter(|(set, share)| {
                self.objects
                    .insert(*set, share.object)
                    .is_some_and(|before| before != share.object)
            })
            .map(|(set, _)| set)
            .collect()
    }

    fn despawn_all(&mut self, commands: &mut Commands) {
        for e in self.sets.drain().flat_map(|(_, entities)| entities) {
            commands.entity(e).try_despawn();
        }
        self.resolved.clear();
        self.objects.clear();
    }
}

fn ffxi_to_bevy_basis() -> Quat {
    Quat::from_rotation_x(std::f32::consts::PI)
}

pub(crate) use ffxi_dat::weather::{find_weat_set, find_weat_type};

// The first texture name a decrypted MMB's models reference.
fn mmb_texture_name(decrypted: &[u8]) -> Option<String> {
    parse_models(decrypted)
        .into_iter()
        .map(|m| m.texture_name)
        .find(|name| !name.is_empty())
}

fn resolve_keyframe(dir: &ChunkNode, id: Option<[u8; 4]>) -> Option<KeyFrameTrack> {
    let id = id?;
    dir.children
        .iter()
        .find(|c| c.chunk.kind == ChunkKind::KeyFrame as u8 && c.chunk.name == id)
        .map(|c| KeyFrameTrack::parse(c.chunk.data))
}

fn resolve_color_tracks(
    dir: &ChunkNode,
    def: &CloudGeneratorDef,
    init_color: [f32; 4],
) -> CloudColorTracks {
    CloudColorTracks {
        r: resolve_keyframe(dir, def.color_r_track),
        g: resolve_keyframe(dir, def.color_g_track),
        b: resolve_keyframe(dir, def.color_b_track),
        alpha: resolve_keyframe(dir, def.alpha_mult_track),
        init_rgb: Vec3::new(init_color[0], init_color[1], init_color[2]),
    }
}

/// Whether a `weat/<type>` generator is a persistent sky sheet drawn on the camera.
///
/// The named canopies always qualify. Other sheets qualify when they follow the
/// camera, run automatically, never expire and are not sun or moon billboards.
/// Mount Zhayolm's `weat/suny/set1` (`bkc1`, `bkc2`, `wlt1`, `ring`) is such a set:
/// the reference sky there shows their texture and their dark, warm tint.
fn is_sky_sheet(name: [u8; 4], stages: &ParticleGeneratorDef) -> bool {
    CLOUD_CANOPY_GENERATOR_NAMES.contains(&name)
        || (stages.follow_camera
            && stages.auto_run
            && stages.max_life_frames == 0.0
            && !matches!(stages.attach_type, AttachType::Sun | AttachType::Moon))
}

/// Every generator under `dir` with the directory that holds it, in DAT order.
///
/// Subdirectories that another module draws (stars, moon, `lens`) are skipped. The `lf*` dirs are
/// entered: their Sun-attached members fail `is_sky_sheet`, their unattached glows pass it.
fn sheet_generators<'a>(
    dir: &'a ChunkNode<'a>,
    out: &mut Vec<(&'a ChunkNode<'a>, &'a ChunkNode<'a>)>,
) {
    for child in &dir.children {
        if child.chunk.kind == ChunkKind::Rmp as u8 || !child.children.is_empty() {
            if !crate::weather_particles::not_a_sky_sheet_dir(child.chunk.name) {
                sheet_generators(child, out);
            }
        } else if child.chunk.kind == ChunkKind::Generator as u8 {
            out.push((child, dir));
        }
    }
}

// The f32 is the mesh's horizontal half-extent (max |x|,|z|), used for rim scaling.
fn build_mesh(decrypted: &[u8]) -> Option<(Mesh, f32)> {
    build_mesh_of(&parse_models(decrypted))
}

fn build_mesh_of(models: &[mmb::MmbModel]) -> Option<(Mesh, f32)> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut half_xz = 0.0f32;

    for m in models {
        if m.vertices.is_empty() || m.indices.is_empty() {
            continue;
        }
        let base = positions.len() as u32;
        let vert_count = m.vertices.len() as u16;
        for v in &m.vertices {
            half_xz = half_xz.max(v.pos[0].abs()).max(v.pos[2].abs());
            positions.push(v.pos);
            normals.push(v.normal);
            uvs.push(v.uv);
            colors.push(mmb::vertex_color_to_linear(v.rgba));
        }
        for t in m.indices.as_chunks::<3>().0 {
            if t[0] < vert_count && t[1] < vert_count && t[2] < vert_count {
                indices.push(base + t[0] as u32);
                indices.push(base + t[1] as u32);
                indices.push(base + t[2] as u32);
            }
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return None;
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    Some((mesh, half_xz))
}

// The mesh a generator link names: the first Mmb of that name in the `weat` container, else
// the first D3m (Reisenjima's `suny` links). Returns the mesh, its horizontal half-extent
// and its first texture name.
fn link_mesh(set: &WeatSet, link: [u8; 4]) -> Option<(Mesh, f32, Option<String>)> {
    if let Some(chunk) = set.first_named(ChunkKind::Mmb, link) {
        let decrypted = mmb::decrypt(chunk.chunk.data).ok()?;
        let (mesh, half_xz) = build_mesh(&decrypted)?;
        return Some((mesh, half_xz, mmb_texture_name(&decrypted)));
    }
    let chunk = set.first_named(ChunkKind::D3m, link)?;
    let mut d3m = ffxi_dat::d3m::D3m::parse(chunk.chunk.name, chunk.chunk.data).ok()?;
    if d3m.vertices.is_empty() {
        return None;
    }
    for v in &mut d3m.vertices {
        v.color = d3m_vertex_color_as_mmb(v.color);
    }
    let half_xz = d3m
        .vertices
        .iter()
        .fold(0.0f32, |m, v| m.max(v.pos[0].abs()).max(v.pos[2].abs()));
    let mesh = kuluu_render_gfx::dat_d3m::d3m_to_mesh(&d3m);
    let name = d3m.texture_name_tokens().1;
    Some((mesh, half_xz, (!name.is_empty()).then_some(name)))
}

/// The colour of a D3m vertex in the units of an MMB copy, which the sky sheet shader reads,
/// with a texture or without. The reference doubles a D3m's vertex colours once and clamps them at 1
/// (docs/charts/world-render-lf-glow-sheets.md). `color` is already doubled; an MMB copy carries
/// that alpha twice as large ([`mmb::VERTEX_ALPHA_DIVISOR`]).
fn d3m_vertex_color_as_mmb(color: [f32; 4]) -> [f32; 4] {
    let [r, g, b, a] = color.map(|c| c.min(1.0));
    [r, g, b, a * D3M_TO_MMB_ALPHA]
}

const D3M_TO_MMB_ALPHA: f32 = mmb::VERTEX_COLOR_DIVISOR / mmb::VERTEX_ALPHA_DIVISOR;

/// Whether the `weat` container holds a D3m of this name that lists no material.
fn is_untextured_d3m(set: &WeatSet, link: [u8; 4]) -> bool {
    set.first_named(ChunkKind::D3m, link)
        .and_then(|c| ffxi_dat::d3m::D3m::parse(c.chunk.name, c.chunk.data).ok())
        .is_some_and(|d3m| d3m.material_count == 0)
}

// Generators and colour tracks come from the set's own directory. Meshes and textures
// resolve by name across the whole `weat` container (WeatSet).
fn build_cloud_layers(
    set: WeatSet,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<FfxiZoneMaterial>,
) -> Vec<CloudLayerBuild> {
    let weat_type = set.dir;
    // Img chunks decode once per build, keyed by chunk offset: cld1 and cld2 share one texture.
    let mut decoded: HashMap<usize, Option<Handle<Image>>> = HashMap::new();
    let mut texture_of = |chunk: &ChunkNode| {
        decoded
            .entry(chunk.chunk.offset)
            .or_insert_with(|| {
                decode_texture(chunk.chunk.data)
                    .ok()
                    .map(|tex| images.add(decoded_canopy_texture_to_image(&tex)))
            })
            .clone()
    };

    let mut generators = Vec::new();
    sheet_generators(weat_type, &mut generators);
    let mut out = Vec::new();
    for (c, parent) in generators {
        let Ok(Some(stages)) = ParticleGeneratorDef::parse(c.chunk.data) else {
            continue;
        };
        if !is_sky_sheet(c.chunk.name, &stages) {
            continue;
        }
        let Ok(Some(def)) = Generator::parse_cloud_generator(c.chunk.name, c.chunk.data) else {
            continue;
        };

        let Some((mesh, half_xz, texture_name)) = link_mesh(&set, def.linked_id) else {
            continue;
        };

        // The mesh's texture name resolves like the mesh itself, first match across `weat`.
        // A name the container does not ship falls back to the set's first Img chunk. No
        // reference observation covers that fallback.
        // A mesh that names no texture, such as the `lf*` glow `sunl`, stays untextured.
        let texture = texture_name
            .map(|name| {
                set.first_texture(&name).or_else(|| {
                    weat_type
                        .children
                        .iter()
                        .find(|c| c.chunk.kind == ChunkKind::Img as u8)
                })
            })
            .and_then(|chunk| texture_of(chunk?));
        let named_canopy = CLOUD_CANOPY_GENERATOR_NAMES.contains(&c.chunk.name);
        let material = materials.add(cloud_material(
            texture,
            def.fog_enabled,
            stages.blend,
            named_canopy,
        ));
        // The reference draws the D3m of a linked name before its MMB, so the D3m's material
        // list picks the stage table even when the MMB copy supplies the mesh here.
        let untextured_d3m =
            (!named_canopy && is_untextured_d3m(&set, def.linked_id)).then_some(stages.blend_byte);

        let placement = CloudPlacement {
            scale: Vec3::from_array(def.scale),
            base_position: def_base_to_vec(&def),
            half_xz,
            scale_tracks: std::array::from_fn(|axis| {
                stages.tod_scale_driven[axis]
                    .then(|| resolve_keyframe(parent, stages.tod_scale_tracks[axis]))
                    .flatten()
            }),
        };
        out.push(CloudLayerBuild {
            name: c.chunk.name,
            star: false,
            mesh: meshes.add(mesh),
            material,
            placement,
            tfactor_alpha: stages.init_color[3],
            untextured_d3m,
            uv_scroll: Vec2::from_array(def.uv_scroll),
            turn: SheetTurn::from_stages(&stages),
            tracks: resolve_color_tracks(parent, &def, stages.init_color),
        });
    }
    if let Some(star_dir) = find_star_dir(weat_type) {
        for c in star_dir
            .children
            .iter()
            .filter(|c| c.chunk.kind == ChunkKind::Generator as u8)
        {
            build_star_generator(c, star_dir, meshes, images, materials, &mut out);
        }
    }
    out
}

/// The TEXTUREFACTOR rgb of a star generator is its initial colour and its alpha is the
/// initial alpha times the `ksta` track, so the canopy tint carries both unchanged.
/// A star generator draws like an additive canopy layer: fixed at its rotation, offset by
/// `base_position`, one mesh per model of its linked Mmb so a textureless glow model
/// is not drawn under the star texture. A generator that links no mesh (`pole`, a
/// sprite sheet) draws nothing here.
fn build_star_generator(
    c: &ChunkNode,
    star_dir: &ChunkNode,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<FfxiZoneMaterial>,
    out: &mut Vec<CloudLayerBuild>,
) {
    let Ok(Some(stages)) = ParticleGeneratorDef::parse(c.chunk.data) else {
        return;
    };
    let Ok(Some(def)) = Generator::parse_cloud_generator(c.chunk.name, c.chunk.data) else {
        return;
    };
    let Some(mesh_chunk) = star_dir
        .children
        .iter()
        .find(|m| m.chunk.kind == ChunkKind::Mmb as u8 && m.chunk.name == def.linked_id)
    else {
        return;
    };
    let Ok(decrypted) = mmb::decrypt(mesh_chunk.chunk.data) else {
        return;
    };
    let models = parse_models(&decrypted);
    let half_xz = models
        .iter()
        .flat_map(|m| &m.vertices)
        .fold(0.0f32, |h, v| h.max(v.pos[0].abs()).max(v.pos[2].abs()));
    let placement = CloudPlacement {
        scale: Vec3::from_array(def.scale),
        base_position: def_base_to_vec(&def),
        half_xz,
        scale_tracks: Default::default(),
    };
    let tracks = resolve_color_tracks(star_dir, &def, stages.init_color);
    for model in &models {
        let Some((mesh, _)) = build_mesh_of(std::slice::from_ref(model)) else {
            continue;
        };
        let texture = star_dir
            .children
            .iter()
            .find(|t| {
                t.chunk.kind == ChunkKind::Img as u8
                    && !model.texture_name.is_empty()
                    && ffxi_dat::texture::extract_texture_name(t.chunk.data).as_deref()
                        == Some(model.texture_name.as_str())
            })
            .and_then(|t| decode_texture(t.chunk.data).ok())
            .map(|t| images.add(decoded_canopy_texture_to_image(&t)));
        let material = materials.add(
            cloud_material(texture, def.fog_enabled, ParticleBlend::Additive, false)
                .with_sort_depth_bias(kuluu_render_gfx::skybox::SKY_SORT_DEPTH_STARS),
        );
        out.push(CloudLayerBuild {
            name: c.chunk.name,
            star: true,
            mesh: meshes.add(mesh),
            material,
            placement: placement.clone(),
            tfactor_alpha: stages.init_color[3],
            untextured_d3m: None,
            uv_scroll: Vec2::ZERO,
            turn: SheetTurn {
                per_frame: Vec3::ZERO,
                ..SheetTurn::from_stages(&stages)
            },
            tracks: tracks.clone(),
        });
    }
}

fn def_base_to_vec(def: &CloudGeneratorDef) -> Vec3 {
    Vec3::new(
        def.base_position[0],
        def.base_position[1],
        def.base_position[2],
    )
}

/// A sky sheet's authored placement: the 0x0F scale, the base offset and the mesh's
/// half width. An axis with an armed time-of-day scale track (0x64..0x66 with 0x40..0x42)
/// takes the track's value in place of the authored scale. The reference draws Mount
/// Zhayolm's `ring` with its world Y scale equal to `tmpy` at 18:04, 19:23 and 20:09.
#[derive(Clone)]
struct CloudPlacement {
    scale: Vec3,
    base_position: Vec3,
    half_xz: f32,
    scale_tracks: [Option<KeyFrameTrack>; 3],
}

impl CloudPlacement {
    fn at(&self, day_fraction: f32) -> PlacedLayer {
        let mut scale = self.scale;
        for (axis, track) in self.scale_tracks.iter().enumerate() {
            if let Some(track) = track {
                scale[axis] = track.sample(day_fraction);
            }
        }
        layer_placement(scale, self.base_position, self.half_xz)
    }
}

// Camera-follow cloud canopies sit on the camera, so their rim (half_xz * authored
// 0x0F scale) is pushed out to at least CLOUD_MIN_RIM so distant terrain stays nearer and
// depth-occludes them. The base offset grows by the same factor: the layer then scales about
// the camera, and every part of it keeps the elevation the authored placement gives it.
// Selbina's fine cld2 sits 40 below the camera; an unscaled offset lifted it ~4 degrees.
// The push moves the sheet through the fog range, so the result also carries the factor that
// gives the authored view depth back.
fn layer_placement(authored: Vec3, base_position: Vec3, half_xz: f32) -> PlacedLayer {
    let rim = half_xz * authored.x.max(authored.z);
    let factor = if rim > 1.0 {
        (CLOUD_MIN_RIM / rim).max(1.0)
    } else {
        1.0
    };
    PlacedLayer {
        scale: authored * factor,
        base_position: base_position * factor,
        fog_distance_scale: factor.recip(),
    }
}

/// A sky sheet's drawn placement about the camera.
struct PlacedLayer {
    scale: Vec3,
    base_position: Vec3,
    /// Multiplies a fragment's view depth to give the depth the reference fogs it at.
    fog_distance_scale: f32,
}

fn id_str(id: [u8; 4]) -> String {
    id.iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect::<String>()
        .trim()
        .to_string()
}

// The canopy runs unlit through the MMB stage table with the ToD tint as its
// TEXTUREFACTOR, blended as its generator says. An alpha-blended sheet that is not a
// named canopy takes the generator stage table instead. Alpha-blended sheets emit their
// gamma-space mix premultiplied (sky_backdrop.wesl sky_layer_blend), and reverse-subtract sheets
// their gamma-space difference (sky_layer_subtract). A darkening sheet still mixes as an
// alpha-blended one: no reference draw of one was observed. The reference draws the fogged
// layer before the unfogged one, so the fogged layer sorts a half step farther, and the
// additive sheet before the alpha-blended one of its fog class.
fn cloud_material(
    texture: Option<Handle<Image>>,
    fog_enabled: bool,
    blend: ParticleBlend,
    named_canopy: bool,
) -> FfxiZoneMaterial {
    let has_texture = if texture.is_some() { 1.0 } else { 0.0 };
    let (alpha_mode, sky_canopy) = match blend {
        ParticleBlend::Additive => (AlphaMode::Add, SkyCanopyChain::Add),
        ParticleBlend::Subtract if named_canopy => {
            (AlphaMode::Premultiplied, SkyCanopyChain::Subtract)
        }
        ParticleBlend::Subtract => (AlphaMode::Premultiplied, SkyCanopyChain::SubtractGenerator),
        ParticleBlend::Blend | ParticleBlend::Darken if named_canopy => {
            (AlphaMode::Premultiplied, SkyCanopyChain::Blend)
        }
        ParticleBlend::Blend | ParticleBlend::Darken => {
            (AlphaMode::Premultiplied, SkyCanopyChain::BlendGenerator)
        }
    };
    let base_depth = if fog_enabled {
        kuluu_render_gfx::skybox::SKY_SORT_DEPTH_FOGGED_CLOUDS
    } else {
        kuluu_render_gfx::skybox::SKY_SORT_DEPTH_CLOUDS
    };
    let sort_depth = if blend == ParticleBlend::Additive {
        base_depth + kuluu_render_gfx::skybox::SKY_SORT_ADDITIVE_OFFSET
    } else {
        base_depth
    };
    FfxiZoneMaterial::new(
        texture,
        kuluu_render_gfx::skinned_ffxi_material::FfxiMaterialFlags {
            flags: Vec4::new(has_texture, 1.0, zone_fog_flag(fog_enabled), 0.0),
        },
        Vec4::ONE,
        Vec4::W,
        alpha_mode,
        kuluu_render_gfx::ffxi_zone_material::FfxiZoneMaterialKey {
            sky_canopy,
            ..kuluu_render_gfx::ffxi_zone_material::FfxiZoneMaterialKey::LEGACY
        },
    )
    .with_sort_depth_bias(sort_depth)
}

#[allow(clippy::too_many_arguments)]
fn rebuild_zone_clouds(
    time: Res<Time>,
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    transition: Res<WeatherTransition>,
    mut state: ResMut<ZoneCloudState>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<FfxiZoneMaterial>>,
    mut spawned: Query<&mut CloudLayer>,
    dats: Res<ZoneDats>,
) {
    let file_id = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    // A zone DAT change replaces every set at once, with no fade. This is an assumption:
    // the reference sky across a zone change is not observed.
    if file_id != state.file_id {
        state.despawn_all(&mut commands);
        state.file_id = file_id;
    }
    let Some(file_id) = file_id else {
        return;
    };

    // The requested weathers the transition draws. With no weather yet the transition
    // targets the container retail falls back to, not weather id 0 (`fine`).
    let live: Vec<WeatherTypeId> = transition.weights().map(|(weather, _)| weather).collect();
    let missing: Vec<WeatherTypeId> = live
        .iter()
        .copied()
        .filter(|weather| !state.resolved.contains_key(weather))
        .collect();

    // Until the DAT lands, its weathers stay missing and the outgoing canopy keeps fading on
    // the transition schedule.
    let landed = match dats.poll(Some(file_id)) {
        Poll::Ready(dat) if !missing.is_empty() => Some(dat),
        _ => None,
    };
    if let Some(dat) = landed {
        let _work = MainThreadWork::start("zone_clouds", Some(file_id));
        match dat {
            None => {
                warn!(
                    file_id,
                    "zone clouds: zone DAT unreadable, no canopy for the new weather"
                );
                for weather in missing {
                    state.resolved.insert(weather, None);
                }
            }
            Some(dat) => {
                let tree = walk_tree(dat.bytes());
                for weather in missing {
                    let weat_set = find_weat_set(&tree, weather);
                    let set = weat_set.map(|found| found.dir.chunk.name);
                    state.resolved.insert(weather, set);
                    let (Some(weat_set), Some(set)) = (weat_set, set) else {
                        info!(
                            file_id,
                            type_ = id_str(weather),
                            "zone clouds: no weat container"
                        );
                        continue;
                    };
                    if state.sets.contains_key(&set) {
                        continue;
                    }
                    // An empty result is content-correct for the shipped DATs whose tags
                    // author no canopy.
                    let layers =
                        build_cloud_layers(weat_set, &mut meshes, &mut images, &mut materials);
                    let entities =
                        spawn_cloud_layers(&mut commands, set, layers, time.elapsed_secs());
                    info!(
                        file_id,
                        type_ = id_str(weather),
                        set = id_str(set),
                        count = entities.len(),
                        "zone clouds built"
                    );
                    state.sets.insert(set, entities);
                }
            }
        }
    }

    // A weather leaves the transition once its weight reaches zero; its canopy goes with it.
    if state.resolved.keys().any(|weather| !live.contains(weather)) {
        state.resolved.retain(|weather, _| live.contains(weather));
        let kept: Vec<WeatherTypeId> = state.resolved.values().flatten().copied().collect();
        let dropped: Vec<WeatherTypeId> = state
            .sets
            .keys()
            .copied()
            .filter(|set| !kept.contains(set))
            .collect();
        for set in dropped {
            for e in state.sets.remove(&set).unwrap_or_default() {
                commands.entity(e).try_despawn();
            }
        }
    }

    for set in state.take_restarts(&transition) {
        for &entity in state.sets.get(&set).into_iter().flatten() {
            if let Ok(mut layer) = spawned.get_mut(entity) {
                layer.spawned_at = time.elapsed_secs();
            }
        }
    }
}

fn spawn_cloud_layers(
    commands: &mut Commands,
    set: WeatherTypeId,
    layers: Vec<CloudLayerBuild>,
    now_secs: f32,
) -> Vec<Entity> {
    layers
        .into_iter()
        .map(|layer| {
            let scale = layer.placement.at(0.0).scale;
            commands
                .spawn((
                    InGameEntity,
                    CloudMesh,
                    CloudLayer {
                        set,
                        placement: layer.placement,
                        tfactor_alpha: layer.tfactor_alpha,
                        untextured_d3m: layer.untextured_d3m,
                        uv_scroll: layer.uv_scroll,
                        turn: layer.turn,
                        spawned_at: now_secs,
                        tracks: layer.tracks,
                        name: layer.name,
                        star: layer.star,
                    },
                    Mesh3d(layer.mesh),
                    MeshMaterial3d(layer.material),
                    Transform::from_rotation(layer.turn.rotation(0.0)).with_scale(scale),
                    Visibility::Inherited,
                    bevy::light::NotShadowCaster,
                    bevy::light::NotShadowReceiver,
                ))
                .id()
        })
        .collect()
}

/// The TEXTUREFACTOR a canopy layer draws with: its own colour track, with the alpha
/// track clamped to 0..1, scaled by the generator's initial alpha and its weather's transition weight. The
/// reference keeps each set's RGB on its own track during a transition and moves only
/// the alpha.
fn cloud_tint(layer: &CloudLayer, day_fraction: f32, weight: f32) -> Vec4 {
    let mut tint = tint_from_tracks(
        &layer.tracks,
        layer.tfactor_alpha,
        day_fraction,
        weight,
        layer.star,
    );
    if let Some(blend_byte) = layer.untextured_d3m {
        tint.w = untextured_d3m_alpha(blend_byte, tint.w);
    }
    tint
}

/// The TEXTUREFACTOR alpha an untextured D3m sheet hands the generator table. That table's alpha
/// stage is 4x (`zone_ffxi.wesl` `sky_canopy_stages`), so the 2x case halves the factor.
fn untextured_d3m_alpha(blend_byte: u8, alpha: f32) -> f32 {
    let alpha = d3m_tfactor_alpha(blend_byte, alpha);
    if d3m_halves_untextured_alpha(blend_byte) {
        alpha * HALVED_ALPHA_GAIN_SCALE
    } else {
        alpha
    }
}

/// 2x over 4x: the two alpha gains of an untextured D3m.
const HALVED_ALPHA_GAIN_SCALE: f32 = 0.5;

fn tint_from_tracks(
    tracks: &CloudColorTracks,
    tfactor_alpha: f32,
    day_fraction: f32,
    weight: f32,
    star: bool,
) -> Vec4 {
    let mut tint = tracks.sample(day_fraction);
    // The `ksta` track peaks at 1.34. The reference applies the weather weight to all of it
    // and clamps the product, so a star holds full alpha while its share is above 1/1.34.
    let share = if star {
        (tint.w * weight).clamp(0.0, 1.0)
    } else {
        tint.w.clamp(0.0, 1.0) * weight
    };
    tint.w = share * tfactor_alpha;
    tint
}

/// Hides every layer while the weather factor is zero. All of them come from a
/// `weat/<type>` directory; the sets stay built, so the option acts on the next frame.
#[allow(clippy::type_complexity)]
fn drive_zone_clouds(
    time: Res<Time>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    transition: Res<WeatherTransition>,
    state: Res<ZoneCloudState>,
    mut materials: ResMut<Assets<FfxiZoneMaterial>>,
    mut touched: ResMut<kuluu_render_gfx::ffxi_zone_material::ZoneMaterialTouched>,
    cam_q: Query<
        &Transform,
        (
            With<kuluu_render_gfx::weather::ZoneViewCamera>,
            Without<CloudLayer>,
        ),
    >,
    mut clouds: Query<(
        &mut Transform,
        &mut Visibility,
        &CloudLayer,
        &MeshMaterial3d<FfxiZoneMaterial>,
    )>,
    sky_fx: Option<Res<kuluu_render_gfx::sun_moon::SkyFxOverride>>,
    (values, cutscene): (
        Option<Res<kuluu_render_core::config_values::ConfigFieldValues>>,
        Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
    ),
) {
    let effects_off =
        crate::weather_particles::weather_factor_zero(values.as_deref(), cutscene.as_deref());
    let stars_off = sky_fx.is_some_and(|ov| ov.stars);
    let cam_pos = cam_q.single().map(|t| t.translation).unwrap_or(Vec3::ZERO);
    let basis = ffxi_to_bevy_basis();
    let day_fraction = kuluu_render_core::vana_time::full_day_fraction(vana_clock.earth_unix_now());
    let now = time.elapsed_secs();
    let frames = now * ROUTINE_FPS;
    let shares = state.set_shares(&transition);

    for (mut xf, mut visibility, layer, mat) in &mut clouds {
        let shown = crate::particle_sim::draw_filter::filter_allows(layer.name, layer.name)
            && !(layer.star && stars_off)
            && !effects_off;
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let placed = layer.placement.at(day_fraction);
        xf.rotation = layer.turn.rotation(now - layer.spawned_at);
        xf.scale = placed.scale;
        xf.translation = cam_pos + basis * placed.base_position;

        // get_mut_untracked: tint/uv flow to the GPU through the persistent
        // buffers in upload_zone_material_buffers; marking the asset Modified
        // here would needlessly rebuild its bind group every frame.
        if let Some(material) = materials.get_mut_untracked(&mat.0) {
            let weight = shares
                .get(&layer.set)
                .map_or(0.0, |share| share.weight)
                .min(1.0);
            material.tint = cloud_tint(layer, day_fraction, weight);
            // TextureCoordinateUpdater integrates UV velocity over elapsed frames.
            let uv = layer.uv_scroll * frames;
            material.uv_offset = Vec4::new(uv.x, uv.y, 0.0, placed.fog_distance_scale);
            touched.mark(mat.0.id());
        }
    }
}

#[derive(Resource, Default)]
struct ZoneMoonState {
    // The moon flag is read out of the CURRENT weather's weat/<tag>, and shipped zone DATs
    // carry the moon directory under only some tags, so the key holds the weather as well
    // as the file id.
    key: Option<(u32, WeatherTypeId)>,
}

fn find_star_dir<'a>(weat_type: &'a ChunkNode<'a>) -> Option<&'a ChunkNode<'a>> {
    weat_type
        .children
        .iter()
        .find(|c| c.chunk.kind == ChunkKind::Rmp as u8 && c.chunk.name == *b"star")
}

// The moon and its halo live in weat/<type>/moon (Selbina fine: moon, kasa); clod ships none.
fn weather_set_has_moon(weat_type: &ChunkNode<'_>) -> bool {
    weat_type
        .children
        .iter()
        .any(|c| c.chunk.kind == ChunkKind::Rmp as u8 && c.chunk.name == *b"moon")
}

fn update_weather_moon(
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    current_weather: Res<kuluu_render_gfx::weather_fx::CurrentWeather>,
    transition: Option<Res<WeatherTransition>>,
    mut state: ResMut<ZoneMoonState>,
    mut weather_moon: ResMut<kuluu_render_gfx::sun_moon::WeatherMoon>,
    dats: Res<ZoneDats>,
) {
    let file_id = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    // The suffixed sets carry their own moon directories, or none.
    let want = transition
        .as_deref()
        .filter(|t| t.suffixed())
        .and_then(WeatherTransition::to)
        .unwrap_or_else(|| weather_type_id_or_default(current_weather.0.map(|w| w as u16)));
    let key = file_id.map(|f| (f, want));
    if key == state.key {
        return;
    }
    if weather_moon.0.is_some() {
        weather_moon.0 = None;
    }
    let Poll::Ready(dat) = dats.poll(file_id) else {
        return;
    };
    state.key = key;
    let Some(dat) = dat else {
        return;
    };
    let _work = MainThreadWork::start("weather_moon", file_id);
    let tree = walk_tree(dat.bytes());
    if let Some(weat_type) = find_weat_type(&tree, want) {
        weather_moon.0 = Some(weather_set_has_moon(weat_type));
    }
}

pub struct ZoneCloudsPlugin;

impl Plugin for ZoneCloudsPlugin {
    fn build(&self, app: &mut App) {
        require_zone_dats(app);
        app.init_resource::<ZoneCloudState>()
            .init_resource::<ZoneMoonState>()
            .init_resource::<kuluu_render_gfx::sun_moon::WeatherMoon>()
            .add_systems(
                Update,
                (rebuild_zone_clouds, drive_zone_clouds)
                    .chain()
                    .after(ZoneDatSet)
                    .after(WeatherTransitionSet),
            )
            .add_systems(
                Update,
                update_weather_moon
                    .after(ZoneDatSet)
                    .after(WeatherTransitionSet),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A late DAT resolves the live weather, and a weather change under the same DAT resolves
    /// the new one.
    #[test]
    fn a_late_dat_and_a_later_weather_both_resolve() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut transition = WeatherTransition::default();
        transition.snap(*b"fine");
        let mut app = app_awaiting_a_dat();
        app.insert_resource(transition)
            .init_resource::<Time>()
            .init_resource::<ZoneCloudState>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<FfxiZoneMaterial>>()
            .add_systems(Update, rebuild_zone_clouds);
        app.update();
        assert!(app.world().resource::<ZoneCloudState>().resolved.is_empty());
        land_empty_dat(&mut app);
        let resolved = |app: &App, weather: WeatherTypeId| {
            let state = app.world().resource::<ZoneCloudState>();
            state.resolved.contains_key(&weather)
        };
        assert!(resolved(&app, *b"fine"));
        app.world_mut()
            .resource_mut::<WeatherTransition>()
            .snap(*b"rain");
        app.update();
        assert!(resolved(&app, *b"rain"));
    }
    const RIVERNE_B01_ZONE: u16 = 29;
    const MOUNT_ZHAYOLM: u16 = 61;

    fn read_zone_dat(root: &ffxi_dat::DatRoot, file_id: u32) -> Option<Vec<u8>> {
        let location = root.resolve(file_id).ok()?;
        std::fs::read(location.path_under(root)).ok()
    }

    fn real_dat_star_layers() -> Option<Vec<CloudLayerBuild>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let bytes = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(RIVERNE_B01_ZONE), None)
            .and_then(|id| read_zone_dat(&root, id))?;
        let tree = walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"fine")?;
        let layers = build_cloud_layers(
            set,
            &mut Assets::default(),
            &mut Assets::default(),
            &mut Assets::default(),
        );
        Some(layers.into_iter().filter(|l| l.star).collect())
    }

    /// Riverne B01 `fine/star`: `sta1` links the `star` mesh (the star01 sprites and a
    /// textureless glow, one mesh each) and `star` links `sta1`. The `pole` sprite sheet
    /// links no mesh.
    #[test]
    fn real_dat_riverne_star_generators_build_one_mesh_per_model() {
        let Some(layers) = real_dat_star_layers() else {
            return;
        };
        let mut names: Vec<String> = layers.iter().map(|l| id_str(l.name)).collect();
        names.sort();
        assert_eq!(names, ["sta1", "sta1", "star"]);
    }

    #[test]
    fn real_dat_star_generators_keep_the_generator_colour_yaw_and_base_position() {
        let Some(layers) = real_dat_star_layers() else {
            return;
        };
        let sta1 = layers.iter().find(|l| l.name == *b"sta1").unwrap();
        assert!((sta1.turn.start.y + 0.873).abs() < 0.01);
        assert_eq!(sta1.turn.per_frame, Vec3::ZERO);
        assert_eq!(sta1.placement.base_position, Vec3::new(0.0, -174.0, 0.0));
        let star = layers.iter().find(|l| l.name == *b"star").unwrap();
        assert!((star.turn.start.y + 0.785).abs() < 0.01);
        assert_eq!(star.placement.base_position, Vec3::new(0.0, -144.0, 0.0));
        let tint = tint_from_tracks(&sta1.tracks, sta1.tfactor_alpha, 0.5, 1.0, true);
        assert_eq!((tint.x * 255.0).round(), 98.0);
        let tint = tint_from_tracks(&star.tracks, star.tfactor_alpha, 0.5, 1.0, true);
        assert_eq!((tint.x * 255.0).round(), 128.0);
    }

    /// The `ksta` track is the whole star fade: 0 through the day, 1.34 at midnight, and
    /// the tint alpha is the generator's initial alpha times it, clamped after the weather
    /// weight.
    #[test]
    fn real_dat_star_alpha_follows_the_ksta_track() {
        let Some(layers) = real_dat_star_layers() else {
            return;
        };
        let sta1 = layers.iter().find(|l| l.name == *b"sta1").unwrap();
        let alpha = |day: f32| tint_from_tracks(&sta1.tracks, sta1.tfactor_alpha, day, 1.0, true).w;
        assert_eq!(alpha(0.5), 0.0);
        let full = 0x80 as f32 / 255.0;
        assert!((alpha(0.0) - full).abs() < 0.005);
        // Midnight's 1.34 keeps full alpha down to a 0.75 weather share, and fades below it.
        let weighted = |w: f32| tint_from_tracks(&sta1.tracks, sta1.tfactor_alpha, 0.0, w, true).w;
        assert!((weighted(0.75) - full).abs() < 0.005);
        assert!((weighted(0.5) - full * 0.67).abs() < 0.005);
        let mid = alpha(0.125);
        assert!(mid > 0.0 && mid < 0x80 as f32 / 255.0);
    }

    #[test]
    fn star_sheet_yaw_is_fixed_for_all_time() {
        let turn = SheetTurn {
            start: Vec3::Y * -0.873,
            ..default()
        };
        assert_eq!(turn.at(0.0), turn.at(5000.0));
    }

    #[test]
    fn canopy_include_filter_covers_primary_cloud_generators() {
        for name in [*b"cld1", *b"cld2"] {
            assert!(CLOUD_CANOPY_GENERATOR_NAMES.contains(&name));
        }
    }

    // The canopy rides the camera, so bevy's AABB-centre depth sort ranks it at
    // 0 — nearest — and draws it over every other transparent object, washing
    // out any nameplate or particle seen against sky (kuluu-w4jf).
    #[test]
    fn canopy_material_sorts_at_the_sky_depth_not_on_the_camera() {
        use bevy::pbr::Material;
        assert_eq!(
            cloud_material(None, false, ParticleBlend::Blend, true).depth_bias(),
            kuluu_render_gfx::skybox::SKY_SORT_DEPTH_CLOUDS
        );
    }

    // The canopy must carry the generator's own fog bit through, not a blanket
    // exemption: retail fogs the overcast cld2 haze sheet and not cld1, and both
    // go through this one constructor.
    #[test]
    fn canopy_material_carries_the_generator_fog_bit() {
        use kuluu_render_gfx::ffxi_zone_material::{ZONE_FLAG_FOGGED, ZONE_FLAG_UNFOGGED};
        assert_eq!(
            cloud_material(None, true, ParticleBlend::Blend, true)
                .material_flags
                .flags
                .z,
            ZONE_FLAG_FOGGED
        );
        assert_eq!(
            cloud_material(None, false, ParticleBlend::Blend, true)
                .material_flags
                .flags
                .z,
            ZONE_FLAG_UNFOGGED
        );
    }

    /// The `fine` haze sheet adds; `clod` blends. Each takes the canopy table.
    #[test]
    fn canopy_material_follows_the_generator_blend() {
        use bevy::pbr::Material;
        let add = cloud_material(None, false, ParticleBlend::Additive, true);
        assert_eq!(add.alpha_mode(), AlphaMode::Add);
        assert_eq!(add.render_key.sky_canopy, SkyCanopyChain::Add);
        let blend = cloud_material(None, false, ParticleBlend::Blend, true);
        assert_eq!(blend.alpha_mode(), AlphaMode::Premultiplied);
        assert_eq!(blend.render_key.sky_canopy, SkyCanopyChain::Blend);
        let sheet = cloud_material(None, false, ParticleBlend::Blend, false);
        assert_eq!(sheet.render_key.sky_canopy, SkyCanopyChain::BlendGenerator);
        assert_eq!(sheet.alpha_mode(), AlphaMode::Premultiplied);
        let canopy = cloud_material(None, false, ParticleBlend::Subtract, true);
        assert_eq!(canopy.render_key.sky_canopy, SkyCanopyChain::Subtract);
        let sheet = cloud_material(None, false, ParticleBlend::Subtract, false);
        assert_eq!(
            sheet.render_key.sky_canopy,
            SkyCanopyChain::SubtractGenerator
        );
        assert_eq!(sheet.alpha_mode(), AlphaMode::Premultiplied);
        assert!(!blend.render_key.generator_stage_chain);
    }

    #[test]
    fn the_additive_canopy_sheet_draws_before_the_blended_one() {
        use bevy::pbr::Material;
        for fog in [false, true] {
            let add = cloud_material(None, fog, ParticleBlend::Additive, true).depth_bias();
            let blend = cloud_material(None, fog, ParticleBlend::Blend, true).depth_bias();
            assert!(add < blend);
        }
        let fogged_add = cloud_material(None, true, ParticleBlend::Additive, true).depth_bias();
        let clear_add = cloud_material(None, false, ParticleBlend::Additive, true).depth_bias();
        let clear_blend = cloud_material(None, false, ParticleBlend::Blend, true).depth_bias();
        assert!(fogged_add < clear_add && fogged_add < clear_blend);
        assert!(fogged_add > kuluu_render_gfx::skybox::SKY_SORT_DEPTH_STARS);
    }

    #[test]
    fn the_fogged_canopy_layer_draws_first() {
        use bevy::pbr::Material;
        let fogged = cloud_material(None, true, ParticleBlend::Blend, true).depth_bias();
        let clear = cloud_material(None, false, ParticleBlend::Blend, true).depth_bias();
        assert!(fogged < clear);
        assert!(fogged > kuluu_render_gfx::skybox::SKY_SORT_DEPTH_STARS);
    }

    /// Northern San d'Oria's canopies carry the TEXTUREFACTOR alpha and blend the
    /// reference logged for them: `clod` 0x4E alpha-blended, the `fine` cld2 sheet
    /// 58 additive.
    #[test]
    fn real_dat_canopy_alpha_and_blend_match_the_reference() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = read_zone_dat(&root, NORTHERN_SANDORIA_ZONE_FILE) else {
            return;
        };
        let tree = walk_tree(&bytes);
        let generator = |want: WeatherTypeId, name: [u8; 4]| {
            let node = find_weat_type(&tree, want).expect("weather");
            let chunk = node
                .children
                .iter()
                .find(|c| c.chunk.kind == ChunkKind::Generator as u8 && c.chunk.name == name)
                .expect("generator");
            ParticleGeneratorDef::parse(chunk.chunk.data)
                .unwrap()
                .unwrap()
        };
        for name in [*b"cld1", *b"cld2"] {
            let def = generator(*b"clod", name);
            assert_eq!((def.init_color[3] * 255.0).round(), 78.0);
            assert_eq!(def.blend, ParticleBlend::Blend);
        }
        let haze = generator(*b"fine", *b"cld2");
        assert_eq!((haze.init_color[3] * 255.0).round(), 58.0);
        assert_eq!(haze.blend, ParticleBlend::Additive);
    }

    /// Reisenjima's `suny` sky links D3m meshes, not Mmb. The reference draws them as four
    /// alpha-blended sheets with TEXTUREFACTOR alpha 0x44, 0x14, 0x13, 0x13.
    #[test]
    fn real_dat_reisenjima_suny_builds_four_d3m_cloud_layers() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(291), None)
            .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"suny").expect("suny");
        let mut meshes = Assets::<Mesh>::default();
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<FfxiZoneMaterial>::default();
        let layers = build_cloud_layers(set, &mut meshes, &mut images, &mut materials);
        let alphas: Vec<(String, u32)> = layers
            .iter()
            .map(|l| (id_str(l.name), (l.tfactor_alpha * 255.0).round() as u32))
            .collect();
        // The reference's cld1 TFACTOR alpha stays at the initial 0x44 while its track
        // runs above 1; cld2..cld4 follow their 0.34 track at 8 h to 0x14, 0x13, 0x13.
        let tint_alpha = |name: &[u8; 4], hour: f32| {
            let l = layers.iter().find(|l| &l.name == name).expect("layer");
            let tint = tint_from_tracks(&l.tracks, l.tfactor_alpha, hour / 24.0, 1.0, false);
            (tint.w * 255.0).round() as u32
        };
        assert_eq!(tint_alpha(b"cld1", 16.8), 0x44);
        assert_eq!(tint_alpha(b"cld2", 8.0), 0x14);
        assert_eq!(tint_alpha(b"cld3", 8.0), 0x13);
        assert_eq!(tint_alpha(b"cld4", 8.0), 0x13);
        assert_eq!(layers.iter().filter(|l| !l.star).count(), 4, "{alphas:?}");
    }

    /// Mount Zhayolm's `lf02` glow sheets share the untextured D3m `sunl`; only `sun2` draws at
    /// blend byte 0x44.
    #[test]
    fn real_dat_zhayolm_sun2_takes_the_halved_alpha_gain() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(MOUNT_ZHAYOLM), None)
            .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"suny").expect("suny");
        let layers = build_cloud_layers(
            set,
            &mut Assets::default(),
            &mut Assets::default(),
            &mut Assets::default(),
        );
        let byte = |name: &[u8; 4]| {
            let layer = layers.iter().find(|l| &l.name == name).expect("layer");
            layer.untextured_d3m.expect("untextured D3m sheet")
        };
        assert!(d3m_halves_untextured_alpha(byte(b"sun2")));
        assert!(!d3m_halves_untextured_alpha(byte(b"sun3")));
        assert!(!d3m_halves_untextured_alpha(byte(b"sun4")));
    }

    #[test]
    fn a_d3m_vertex_reads_as_its_mmb_copy_does() {
        assert_eq!(
            d3m_vertex_color_as_mmb([1.5, 0.5, 0.25, 0.484375]),
            [1.0, 0.5, 0.25, 0.96875]
        );
        assert_eq!(d3m_vertex_color_as_mmb([0.0, 0.0, 0.0, 1.5])[3], 2.0);
    }

    // Reisenjima's `suny` sheets are textured D3m meshes with no MMB copy.
    #[test]
    fn a_textured_d3m_only_link_builds_its_colours_in_mmb_units() {
        use bevy::mesh::VertexAttributeValues;
        const DIRECTORY: u8 = ChunkKind::Rmp as u8;
        const LINK: [u8; 4] = *b"suny";
        fn chunk(name: [u8; 4], kind: u8, body: &[u8]) -> Vec<u8> {
            let units = 1 + body.len().div_ceil(16) as u32;
            let mut out = name.to_vec();
            out.extend_from_slice(&((units << 7) | u32::from(kind)).to_le_bytes());
            out.resize(16, 0);
            out.extend_from_slice(body);
            out.resize(units as usize * 16, 0);
            out
        }

        let mut body = vec![0u8; ffxi_dat::d3m::D3M_VERTEX_OFFSET];
        body[0..4].copy_from_slice(&ffxi_dat::d3m::D3M_MAGIC.to_le_bytes());
        body[0x04] = 1;
        body[0x06..0x08].copy_from_slice(&1u16.to_le_bytes());
        for _ in 0..3 {
            let mut vertex = [0u8; ffxi_dat::d3m::D3M_VERTEX_STRIDE];
            vertex[24..28].copy_from_slice(&0x30C0_4020u32.to_le_bytes());
            body.extend_from_slice(&vertex);
        }
        let mut dat = chunk(*b"weat", DIRECTORY, &[]);
        dat.extend(chunk(*b"suny", DIRECTORY, &[]));
        dat.extend(chunk(LINK, ChunkKind::D3m as u8, &body));
        dat.extend(chunk(*b"end ", ChunkKind::Terminate as u8, &[]));
        dat.extend(chunk(*b"end ", ChunkKind::Terminate as u8, &[]));

        let tree = ffxi_dat::chunk::walk_tree(&dat);
        let set = ffxi_dat::weather::find_weat_set(&tree, *b"suny").expect("weat/suny");
        let (mesh, _, _) = link_mesh(&set, LINK).expect("the D3m link builds");
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("vertex colours");
        };
        assert_eq!(colors[0], [1.0, 0.5, 0.25, 0.75]);
    }

    #[test]
    fn an_untextured_d3m_sheet_halves_and_promotes_at_blend_byte_44_only() {
        const BLEND: u8 = 0x44;
        const ADDITIVE: u8 = 0x48;
        let just_under = 0x7E as f32 / u8::MAX as f32;
        let at_threshold = 0x7F as f32 / u8::MAX as f32;
        assert_eq!(untextured_d3m_alpha(BLEND, just_under), just_under / 2.0);
        assert_eq!(untextured_d3m_alpha(BLEND, at_threshold), 0.5);
        assert_eq!(untextured_d3m_alpha(ADDITIVE, at_threshold), at_threshold);
    }

    /// Both `fine` sheets of Reisenjima take fog, and only `cld2` adds, so only `cld2` fogs to
    /// black (zone_ffxi.wesl blend_fog).
    #[test]
    fn real_dat_reisenjima_fine_haze_is_a_fogged_additive_sheet() {
        use kuluu_render_gfx::ffxi_zone_material::ZONE_FLAG_FOGGED;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(291), None)
            .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"fine").expect("fine");
        let mut meshes = Assets::<Mesh>::default();
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<FfxiZoneMaterial>::default();
        let layers = build_cloud_layers(set, &mut meshes, &mut images, &mut materials);
        for (name, chain) in [
            (b"cld1", SkyCanopyChain::Blend),
            (b"cld2", SkyCanopyChain::Add),
        ] {
            let layer = layers.iter().find(|l| &l.name == name).expect("layer");
            let material = materials.get(&layer.material).expect("material");
            assert_eq!(material.render_key.sky_canopy, chain);
            assert_eq!(material.material_flags.flags.z, ZONE_FLAG_FOGGED);
        }
    }

    /// The reference draws Riverne B01's `map1` with a reverse subtract over its night sky.
    #[test]
    fn real_dat_riverne_map1_subtracts_from_the_sky() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) =
            ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(RIVERNE_B01_ZONE), None)
                .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"fine").expect("fine");
        let mut meshes = Assets::<Mesh>::default();
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<FfxiZoneMaterial>::default();
        let layers = build_cloud_layers(set, &mut meshes, &mut images, &mut materials);
        let chain = |name: &[u8; 4]| {
            let layer = layers.iter().find(|l| &l.name == name).expect("layer");
            let material = materials.get(&layer.material).expect("material");
            material.render_key.sky_canopy
        };
        assert_eq!(chain(b"map1"), SkyCanopyChain::SubtractGenerator);
        assert_eq!(chain(b"mapf"), SkyCanopyChain::BlendGenerator);
    }

    // Pushing the rim out must not move the canopy across the sky: each authored point keeps
    // its elevation from the camera.
    #[test]
    fn the_pushed_out_canopy_keeps_its_authored_elevations() {
        // Selbina's fine cld2.
        let def = CloudGeneratorDef {
            name: *b"cld2",
            attach: 0,
            follow_camera: true,
            linked_id: *b"cld_",
            linked_type: 0,
            base_position: [0.0, 40.0, 0.0],
            scale: [14.0, 13.0, 14.0],
            uv_scroll: [0.0; 2],
            color_r_track: None,
            color_g_track: None,
            color_b_track: None,
            alpha_mult_track: None,
            fog_enabled: false,
        };
        let half_xz = 39.85;
        let PlacedLayer {
            scale,
            base_position: base,
            fog_distance_scale,
        } = layer_placement(
            Vec3::from_array(def.scale),
            Vec3::from_array(def.base_position),
            half_xz,
        );
        assert!(
            scale.x * half_xz > CLOUD_MIN_RIM - 1.0,
            "the rim is pushed out"
        );
        let elevation = |scale: Vec3, base: Vec3, r: f32, y: f32| {
            let p = Vec3::new(r, y, 0.0) * scale + base;
            p.y.atan2(p.x).to_degrees()
        };
        let authored = (
            Vec3::from_array(def.scale),
            Vec3::from_array(def.base_position),
        );
        // cld_ ring samples: inner edge, mid ring, outer edge.
        for (r, y) in [(14.5, -16.33), (34.0, -7.5), (39.85, 0.0)] {
            let want = elevation(authored.0, authored.1, r, y);
            let got = elevation(scale, base, r, y);
            assert!((got - want).abs() < 1e-3, "r {r}: {got} vs authored {want}");
            let distance = |scale: Vec3, base: Vec3| (Vec3::new(r, y, 0.0) * scale + base).length();
            let fogged_at = distance(scale, base) * fog_distance_scale;
            let want = distance(authored.0, authored.1);
            assert!(
                (fogged_at - want).abs() < 0.05,
                "r {r}: fogged at {fogged_at}, not {want}"
            );
        }
    }

    // Selbina: the clear-sky set carries the moon, the overcast one does not.
    #[test]
    fn real_dat_only_weather_sets_with_a_moon_directory_show_the_moon() {
        const SELBINA: u16 = 248;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(SELBINA), None)
            .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let set = |want: WeatherTypeId| {
            find_weat_type(&tree, want)
                .filter(|n| n.chunk.name == want)
                .map(weather_set_has_moon)
        };
        assert_eq!(set(*b"fine"), Some(true));
        assert_eq!(set(*b"clod"), Some(false));
    }

    // A sheet's name, its tint at noon, and its time-of-day scale tracks.
    type SheetSample = (String, Vec4, [Option<KeyFrameTrack>; 3]);

    fn real_dat_sky_sheets(zone: u16, want: WeatherTypeId) -> Option<Vec<SheetSample>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let bytes = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None)
            .and_then(|id| read_zone_dat(&root, id))?;
        let tree = walk_tree(&bytes);
        let set = find_weat_type(&tree, want)?;
        let mut generators = Vec::new();
        sheet_generators(set, &mut generators);
        Some(
            generators
                .into_iter()
                .filter_map(|(c, parent)| {
                    let stages = ParticleGeneratorDef::parse(c.chunk.data).ok()??;
                    if !is_sky_sheet(c.chunk.name, &stages) {
                        return None;
                    }
                    let def =
                        Generator::parse_cloud_generator(c.chunk.name, c.chunk.data).ok()??;
                    let tracks = resolve_color_tracks(parent, &def, stages.init_color);
                    let scale_tracks = std::array::from_fn(|axis| {
                        stages.tod_scale_driven[axis]
                            .then(|| resolve_keyframe(parent, stages.tod_scale_tracks[axis]))
                            .flatten()
                    });
                    Some((id_str(c.chunk.name), tracks.sample(0.5), scale_tracks))
                })
                .collect(),
        )
    }

    // Mount Zhayolm's fine-weather sky is the `set1` sheets nested one level down; La Theine's
    // is its two named canopies. `bkc2` has no colour track and keeps its initial (4, 6, 8).
    #[test]
    fn real_dat_nested_sky_sheets_draw_with_their_own_tracks() {
        let Some(zhayolm) = real_dat_sky_sheets(61, *b"suny") else {
            return;
        };
        // The unattached `lf*` glows draw too; real_dat_lf_dirs_draw_only_their_unattached_glows
        // covers them.
        let zhayolm: Vec<_> = zhayolm
            .into_iter()
            .filter(|(n, ..)| !n.starts_with("sun"))
            .collect();
        let names: Vec<&str> = zhayolm.iter().map(|(n, ..)| n.as_str()).collect();
        assert_eq!(names, ["bkc2", "wlt1", "bkc1", "ring"]);
        // The reference draws `ring` with a world Y scale of 86.68, 60.68 and 62.22 at
        // 18:04, 19:23 and 20:09; the authored 0x0F Y is 100.
        let [None, Some(ring_y), None] = &zhayolm[3].2 else {
            panic!("ring scales only Y by time of day");
        };
        for (hour, want) in [(18.0 + 4.0 / 60.0, 86.68), (19.0 + 23.0 / 60.0, 60.68)] {
            let got = ring_y.sample(hour / 24.0);
            assert!((got - want).abs() < 1.0, "ring Y at {hour}: {got}");
        }
        assert!(zhayolm[..3]
            .iter()
            .all(|(_, _, t)| t.iter().all(Option::is_none)));
        let bkc2 = zhayolm[0].1;
        let stored = Vec3::new(4.0, 6.0, 8.0) / 255.0;
        assert!(bkc2.truncate().distance(stored) < 1e-6, "bkc2 tint {bkc2}");
        assert!(
            (zhayolm[2].1.x - 0.074).abs() < 0.002,
            "bkc1 noon red {}",
            zhayolm[2].1
        );

        let la_theine = real_dat_sky_sheets(102, *b"suny").expect("La Theine DAT");
        let names: Vec<&str> = la_theine.iter().map(|(n, ..)| n.as_str()).collect();
        assert_eq!(names, ["cld1", "cld2"]);
    }

    // The `lf*` dirs hold the Sun-attached lens-flare generators (`sun1`, `sun5`), which stay with
    // lens_flare.rs and celestial_particles.rs, and the unattached camera-follow glows (`sun2` to
    // `sun4`), which draw here as sky sheets.
    #[test]
    fn real_dat_lf_dirs_draw_only_their_unattached_glows() {
        let Some(zhayolm) = real_dat_sky_sheets(61, *b"suny") else {
            return;
        };
        let mut glows: Vec<&str> = zhayolm
            .iter()
            .map(|(n, ..)| n.as_str())
            .filter(|n| n.starts_with("sun"))
            .collect();
        glows.sort_unstable();
        assert_eq!(glows, ["sun2", "sun3", "sun4"]);
    }

    #[test]
    fn lf_dirs_are_entered_but_star_moon_and_lens_are_not() {
        use crate::weather_particles::not_a_sky_sheet_dir;
        assert!(!not_a_sky_sheet_dir(*b"lf02"));
        assert!(!not_a_sky_sheet_dir(*b"lf00"));
        for dir in [*b"star", *b"moon", *b"lens"] {
            assert!(not_a_sky_sheet_dir(dir));
        }
    }

    // Selbina's fine canopy mesh names `fine_a01`. The reference binds the 256x128 DXT3 copy
    // under dryw, which precedes fine's own Bgra32 copy in file order.
    #[test]
    fn real_dat_selbina_fine_canopy_binds_the_first_texture_in_the_weat_container() {
        const SELBINA: u16 = 248;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(SELBINA), None)
            .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let Some(set) = find_weat_set(&tree, *b"fine").filter(|s| s.dir.chunk.name == *b"fine")
        else {
            return;
        };
        let mesh = set
            .first_named(ChunkKind::Mmb, *b"cld_")
            .and_then(|c| mmb::decrypt(c.chunk.data).ok())
            .expect("cld_ mesh");
        let name = mmb_texture_name(&mesh).expect("cld_ names a texture");
        assert_eq!(name, "fine_a01");
        let tex = set.first_texture(&name).expect("fine_a01 ships");
        assert_eq!(
            ffxi_dat::texture::extract_texture_tokens(tex.chunk.data).map(|(ns, _)| ns),
            Some("dryw".to_string())
        );
        let decoded = decode_texture(tex.chunk.data).expect("decodes");
        assert_eq!((decoded.width, decoded.height), (256, 128));
    }

    // Bibiki Bay's suny canopy texture is palettized and its clod canopy texture is DXT3.
    // The canopy stage doubles texel alpha, so both must reach it at the stored scale:
    // suny_a01's stored alpha peaks at 0x71.
    #[test]
    fn real_dat_bibiki_canopy_textures_keep_stored_alpha() {
        const BIBIKI_BAY_ZONE_FILE: u32 = 104;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = read_zone_dat(&root, BIBIKI_BAY_ZONE_FILE) else {
            return;
        };
        let tree = walk_tree(&bytes);
        let canopy = |set_name: WeatherTypeId, texture: &str| {
            let set = find_weat_set(&tree, set_name)
                .filter(|s| s.dir.chunk.name == set_name)
                .expect("canopy set ships");
            let chunk = set.first_texture(texture).expect("canopy texture ships");
            let decoded = decode_texture(chunk.chunk.data).expect("decodes");
            let image = decoded_canopy_texture_to_image(&decoded);
            (decoded, image.data.expect("CPU texels"))
        };

        let (suny, suny_texels) = canopy(*b"suny", "suny_a01");
        assert!(matches!(
            suny.alpha_scale,
            ffxi_dat::texture::AlphaScale::Doubled { .. }
        ));
        let peak = suny_texels.as_chunks::<4>().0.iter().map(|p| p[3]).max();
        assert_eq!(peak, Some(0x71));

        let (clod, clod_texels) = canopy(*b"clod", "clod_a01");
        assert_eq!(clod.alpha_scale, ffxi_dat::texture::AlphaScale::Stored);
        let mut expected = clod.rgba.clone();
        ffxi_dat::texture::resolve_dxt3_alpha_dither(&mut expected, clod.width, clod.height);
        assert_eq!(clod_texels, expected);
    }

    const NORTHERN_SANDORIA_ZONE_FILE: u32 = 331;

    const FADE_SECS: f32 = 60.0;

    /// A transition from `from` to `to`, `elapsed` seconds after the change.
    fn transition(from: WeatherTypeId, to: WeatherTypeId, elapsed: f32) -> WeatherTransition {
        let mut transition = WeatherTransition::default();
        transition.snap(from);
        transition.begin(to, 0.0, FADE_SECS);
        transition.advance(elapsed);
        transition
    }

    // Each canopy set keeps its own colour track. Only its alpha follows the transition:
    // the incoming set by w, the outgoing set by 1 - w.
    #[test]
    fn canopy_alpha_follows_its_weather_share_of_the_transition() {
        const QUARTER: f32 = FADE_SECS / 4.0;
        const TFACTOR_ALPHA: f32 = 0.5;
        let (fine, clod) = (*b"fine", *b"clod");
        let mut state = ZoneCloudState::default();
        state.resolved.insert(fine, Some(fine));
        state.resolved.insert(clod, Some(clod));

        let shares = state.set_shares(&transition(fine, clod, QUARTER));
        assert!((shares[&clod].weight - 0.25).abs() < 1e-6);
        assert!((shares[&fine].weight - 0.75).abs() < 1e-6);

        let layer = CloudLayer {
            set: clod,
            placement: CloudPlacement {
                scale: Vec3::ONE,
                base_position: Vec3::ZERO,
                half_xz: 1.0,
                scale_tracks: [None, None, None],
            },
            tfactor_alpha: TFACTOR_ALPHA,
            untextured_d3m: None,
            uv_scroll: Vec2::ZERO,
            turn: SheetTurn::default(),
            spawned_at: 0.0,
            tracks: CloudColorTracks::default(),
            name: *b"cld1",
            star: false,
        };
        let tint = cloud_tint(&layer, 0.5, shares[&clod].weight);
        assert_eq!(
            tint.truncate(),
            Vec3::ONE,
            "the weight leaves the colour alone"
        );
        assert!((tint.w - 0.25 * TFACTOR_ALPHA).abs() < 1e-6);
    }

    // Two requested weathers can fall back to one container. That set draws once, at the
    // newer weather's weight, and restarts when the newer weather arrives.
    #[test]
    fn a_shared_canopy_set_restarts_at_the_newer_weathers_weight() {
        let (suny, rain) = (*b"suny", *b"rain");
        let mut state = ZoneCloudState::default();
        state.resolved.insert(suny, Some(suny));
        let mut sky = WeatherTransition::default();
        sky.snap(suny);
        assert!(
            state.take_restarts(&sky).is_empty(),
            "a first set is new, not restarted"
        );

        state.resolved.insert(rain, Some(suny));
        sky.begin(rain, 0.0, FADE_SECS);
        assert_eq!(state.take_restarts(&sky), [suny]);
        assert_eq!(state.set_shares(&sky)[&suny].weight, 0.0);

        sky.advance(FADE_SECS / 4.0);
        assert!(state.take_restarts(&sky).is_empty());
        let shares = state.set_shares(&sky);
        assert_eq!(shares.len(), 1);
        assert!((shares[&suny].weight - 0.25).abs() < 1e-6);
    }

    #[test]
    fn weather_effects_off_hides_the_weather_sheets_until_it_is_on_or_held() {
        use crate::weather_particles::WEATHER_EFFECTS;
        use kuluu_render_core::config_values::ConfigFieldValues;
        use kuluu_render_core::cutscene_mode::CutsceneMode;

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::vana_time::VanaClock>()
            .init_resource::<WeatherTransition>()
            .init_resource::<ZoneCloudState>()
            .init_resource::<Assets<FfxiZoneMaterial>>()
            .init_resource::<kuluu_render_gfx::ffxi_zone_material::ZoneMaterialTouched>()
            .init_resource::<ConfigFieldValues>()
            .init_resource::<CutsceneMode>()
            .add_systems(Update, drive_zone_clouds);
        let layer = |star: bool| CloudLayer {
            set: *b"fine",
            placement: CloudPlacement {
                scale: Vec3::ONE,
                base_position: Vec3::ZERO,
                half_xz: 1.0,
                scale_tracks: [None, None, None],
            },
            tfactor_alpha: 1.0,
            untextured_d3m: None,
            uv_scroll: Vec2::ZERO,
            turn: SheetTurn::default(),
            spawned_at: 0.0,
            tracks: CloudColorTracks::default(),
            name: *b"cld2",
            star,
        };
        let mut spawn = |star: bool| {
            app.world_mut()
                .spawn((
                    layer(star),
                    Transform::default(),
                    Visibility::Inherited,
                    MeshMaterial3d(Handle::<FfxiZoneMaterial>::default()),
                ))
                .id()
        };
        let weather_sheets = [spawn(false), spawn(true)];
        // A sheet that no weather set owns carries no `CloudLayer`.
        let other_sheet = app
            .world_mut()
            .spawn((Transform::default(), Visibility::Inherited))
            .id();

        let mut check = |value: u16, held: bool, want: Visibility| {
            app.world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(WEATHER_EFFECTS, value);
            app.world_mut()
                .resource_mut::<CutsceneMode>()
                .weather_factor_held = held;
            app.update();
            let visibility = |e: Entity| *app.world().get::<Visibility>(e).expect("sheet");
            for sheet in weather_sheets {
                assert_eq!(visibility(sheet), want, "option {value}, held {held}");
            }
            assert_eq!(visibility(other_sheet), Visibility::Inherited);
        };
        check(1, false, Visibility::Inherited);
        check(0, false, Visibility::Hidden);
        check(0, true, Visibility::Inherited);
        check(0, false, Visibility::Hidden);
        check(1, false, Visibility::Inherited);
    }

    // Selbina (248) `fine`: cld1 spins 0.00017453 rad per 60 Hz frame from yaw 0, and
    // cld2 starts at yaw -0.698 with no spin (docs/sky-canopy-tfactor-drawlog-implement-e757-w8-20261219.json).
    #[test]
    fn canopy_yaw_starts_at_the_dat_yaw_and_spins_per_60hz_frame() {
        let cld1 = SheetTurn {
            per_frame: Vec3::Y * 0.000_174_53,
            ..default()
        };
        let cld2 = SheetTurn {
            start: Vec3::Y * -0.698,
            ..default()
        };
        assert_eq!(cld1.at(0.0), Vec3::ZERO);
        assert!((cld1.at(1.0).y - 0.010_472).abs() < 1e-5);
        assert!((cld1.at(10.0).y - 0.1047).abs() < 1e-4);
        assert_eq!(cld2.at(0.0).y, -0.698);
        assert_eq!(cld2.at(10.0).y, -0.698);
        let turned = cld2.rotation(0.0) * Vec3::X;
        let expected = ffxi_to_bevy_basis() * Quat::from_rotation_y(-0.698) * Vec3::X;
        assert!(turned.abs_diff_eq(expected, 1e-6));
    }

    /// Riverne's cloud banks set the X-first order. A tilt and a yaw give different
    /// directions in the two orders.
    #[test]
    fn a_tilted_sheet_turns_in_its_dat_axis_order() {
        let turn = |zyx| SheetTurn {
            start: Vec3::new(-0.436, 1.571, 0.0),
            per_frame: Vec3::ZERO,
            zyx,
        };
        let (tilt, yaw) = (Quat::from_rotation_x(-0.436), Quat::from_rotation_y(1.571));
        let basis = ffxi_to_bevy_basis();
        let up = |q: Quat| q * Vec3::NEG_Y;
        assert!(up(turn(true).rotation(0.0)).abs_diff_eq(up(basis * yaw * tilt), 1e-5));
        assert!(up(turn(false).rotation(0.0)).abs_diff_eq(up(basis * tilt * yaw), 1e-5));
    }

    /// Ru'Aun Gardens' `fine` `cld1` dome hangs below the camera; its `cld2` ring keeps to
    /// the sky above it.
    #[test]
    fn real_dat_ruaun_cloud_sea_hangs_below_the_camera() {
        const RUAUN_GARDENS: u16 = 130;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(RUAUN_GARDENS), None)
            .and_then(|id| read_zone_dat(&root, id))
        else {
            return;
        };
        let tree = walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"fine").expect("fine");
        let mut meshes = Assets::<Mesh>::default();
        let layers = build_cloud_layers(
            set,
            &mut meshes,
            &mut Assets::default(),
            &mut Assets::default(),
        );
        // Mean height over the camera, in drawn units.
        let mean_height = |name: &[u8; 4]| {
            let layer = layers.iter().find(|l| &l.name == name).expect("layer");
            let placed = layer.placement.at(0.0);
            let mesh = meshes.get(&layer.mesh).expect("mesh");
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|a| a.as_float3())
                .expect("positions");
            let place = Transform::from_translation(ffxi_to_bevy_basis() * placed.base_position)
                .with_rotation(layer.turn.rotation(0.0))
                .with_scale(placed.scale);
            points
                .iter()
                .map(|&p| place.transform_point(Vec3::from_array(p)).y)
                .sum::<f32>()
                / points.len() as f32
        };
        assert!(
            mean_height(b"cld1") < 0.0,
            "the cloud sea is over the camera"
        );
        assert!(
            mean_height(b"cld2") > 0.0,
            "the cloud ring is under the camera"
        );
    }
}
