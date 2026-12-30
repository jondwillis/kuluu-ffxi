//! The effect the reference draws for the area cursor, read from the install: file 52743, the
//! model of the sub-actor it loads for a spell's range (routine `clp0`) or a ground target
//! (routine `clp1`). Chart: docs/charts/area-spell-cursor-effect.md.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

use ffxi_dat::d3m::D3m;
use ffxi_dat::particle_gen::{KeyFrameCurve, KeyFrameTrack, ParticleGeneratorDef};
use ffxi_dat::scheduler::Scheduler;
use ffxi_dat::texture::DecodedTexture;
use ffxi_dat::{walk, Chunk, ChunkKind, DatRoot};

/// The DAT file of both cursor kinds.
const CURSOR_FILE_ID: u32 = 52743;
const RANGE_ROUTINE: [u8; 4] = *b"clp0";
const GROUND_ROUTINE: [u8; 4] = *b"clp1";
/// Routine and particle frames per second.
const FRAMES_PER_SECOND: f32 = 60.0;
/// The range actor's vertical scale is this share of the radius plus
/// [`RANGE_HEIGHT_BASE`] (FFXiMain.dll reference-november, function 0x100CA310).
const RANGE_HEIGHT_PER_YALM: f32 = 0.15;
const RANGE_HEIGHT_BASE: f32 = 1.0;
/// The ground-target actor's vertical scale (function 0x100CA730).
const GROUND_HEIGHT: f32 = 1.0;
/// The texture offset of an element wraps at this value.
const UV_OFFSET_WRAP: f32 = 2.0;
/// Turns of the golden ratio spread the random yaws of successive elements.
const YAW_SPREAD: f32 = 0.618_034;

/// The scale of the sub-actor that carries the effect, for a circle of `radius` yalms.
pub(super) fn actor_scale(radius: f32, ground: bool) -> Vec3 {
    let height = if ground {
        GROUND_HEIGHT
    } else {
        RANGE_HEIGHT_PER_YALM * radius + RANGE_HEIGHT_BASE
    };
    Vec3::new(radius, height, radius)
}

/// One generator of a cursor routine with everything its elements sample.
struct LayerData {
    born_frame: u32,
    def: ParticleGeneratorDef,
    mesh: D3m,
    texture: DecodedTexture,
    dat_offset: usize,
    scale_x: Option<KeyFrameTrack>,
    scale_z: Option<KeyFrameTrack>,
    alpha: Option<KeyFrameTrack>,
    offset_v: Option<KeyFrameTrack>,
}

/// The generators of one routine, which restarts every `period_frames`.
struct KindData {
    period_frames: u32,
    layers: Vec<LayerData>,
}

fn chunk<'a>(chunks: &[Chunk<'a>], kind: ChunkKind, name: [u8; 4]) -> Option<Chunk<'a>> {
    chunks
        .iter()
        .find(|c| c.name == name && ChunkKind::from_u8(c.kind) == Some(kind))
        .copied()
}

fn track(
    chunks: &[Chunk<'_>],
    name: Option<[u8; 4]>,
    curve: KeyFrameCurve,
) -> Option<KeyFrameTrack> {
    let mut track = KeyFrameTrack::parse(chunk(chunks, ChunkKind::KeyFrame, name?)?.data);
    track.curve = curve;
    Some(track)
}

fn read_layer(chunks: &[Chunk<'_>], name: [u8; 4], born_frame: u32) -> Option<LayerData> {
    let generator = chunk(chunks, ChunkKind::Generator, name)?;
    let def = ParticleGeneratorDef::parse(generator.data).ok()??;
    let body = chunk(chunks, ChunkKind::D3m, def.mesh_id)?;
    let mut mesh = D3m::parse(body.name, body.data).ok()?;
    // Read with the sub-actor's model, outside a zone load.
    mesh.keep_raw_vertex_colors();
    // The second half of the material's 16-byte name is the Img chunk's name.
    let texture_name: [u8; 4] = mesh.texture_name[8..12].try_into().ok()?;
    let texture =
        ffxi_dat::texture::decode_texture(chunk(chunks, ChunkKind::Img, texture_name)?.data)
            .ok()?;
    Some(LayerData {
        born_frame,
        mesh,
        texture,
        dat_offset: generator.offset,
        scale_x: track(chunks, def.scale_x_track, def.scale_track_curves[0]),
        scale_z: track(chunks, def.scale_z_track, def.scale_track_curves[2]),
        alpha: track(chunks, def.alpha_track, def.alpha_track_curve),
        offset_v: track(chunks, def.uv_tracks[1], def.uv_track_curves[1]),
        def,
    })
}

fn read_kind(bytes: &[u8], routine: [u8; 4]) -> Option<KindData> {
    let chunks: Vec<Chunk<'_>> = walk(bytes).filter_map(Result::ok).collect();
    let body = chunk(&chunks, ChunkKind::Scheduler, routine)?;
    let stages = Scheduler::parse(body.name, body.data).ok()?.stages;
    let period_frames = stages
        .iter()
        .map(|s| s.frame + s.stage.delay_u32())
        .max()
        .filter(|&frames| frames > 0)?;
    let layers: Vec<LayerData> = stages
        .iter()
        .filter_map(|s| read_layer(&chunks, s.stage.id, s.frame))
        .collect();
    (!layers.is_empty()).then_some(KindData {
        period_frames,
        layers,
    })
}

/// The elements of one generator alive `age` frames after the cursor opened, as
/// (emission number, frames since its emission).
fn live_elements(age: f32, born_frame: u32, period: u32, life: f32) -> Vec<(u32, f32)> {
    let (born_frame, period) = (born_frame as f32, period as f32);
    if age < born_frame || life <= 0.0 {
        return Vec::new();
    }
    let newest = ((age - born_frame) / period) as u32;
    (0..=newest)
        .rev()
        .map(|n| (n, age - born_frame - n as f32 * period))
        .take_while(|&(_, old)| old < life)
        .collect()
}

/// What one element shows at one age.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ElementState {
    scale: Vec3,
    /// The element colour, which the stage table reads as TEXTUREFACTOR.
    factor: [f32; 4],
    uv_offset: Vec2,
}

fn element_state(layer: &LayerData, frames_old: f32) -> ElementState {
    let def = &layer.def;
    let progress = frames_old / def.max_life_frames;
    let sample = |track: &Option<KeyFrameTrack>, seed: f32| {
        track
            .as_ref()
            .map_or(seed, |t| t.sample_from(progress, Some(seed)))
    };
    let [r, g, b, a] = def.init_color;
    // A V track replaces the scrolled offset on every update.
    let offset_v = match &layer.offset_v {
        Some(track) => track.sample_from(progress, Some(0.0)),
        None => def.uv_scroll[1] * frames_old,
    };
    ElementState {
        scale: Vec3::new(
            sample(&layer.scale_x, def.init_scale[0]),
            def.init_scale[1],
            sample(&layer.scale_z, def.init_scale[2]),
        ),
        factor: [r, g, b, sample(&layer.alpha, a)],
        uv_offset: Vec2::new(def.uv_scroll[0] * frames_old, offset_v) % UV_OFFSET_WRAP,
    }
}

/// The yaw of the `n`th element, spread over the generator's rotation variance.
fn element_yaw(def: &ParticleGeneratorDef, n: u32) -> f32 {
    let bound = def.rotation_variance.map_or(0.0, |v| v[1].min(TAU / 2.0));
    def.init_rotation[1] + bound * (2.0 * (n as f32 * YAW_SPREAD).fract() - 1.0)
}

/// An element mesh in Bevy's axes: the DAT frame flips y and z.
fn element_mesh(mesh: &D3m, state: &ElementState) -> Mesh {
    let count = mesh.vertices.len();
    let positions: Vec<[f32; 3]> = mesh
        .vertices
        .iter()
        .map(|v| [v.pos[0], -v.pos[1], -v.pos[2]])
        .collect();
    let colors: Vec<[f32; 4]> = mesh.vertices.iter().map(|v| v.color).collect();
    let mut out = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    out.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    out.insert_attribute(Mesh::ATTRIBUTE_UV_0, offset_uvs(mesh, state.uv_offset));
    out.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    out.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![state.factor; count]);
    out.insert_indices(Indices::U32((0..count as u32).collect()));
    out
}

fn offset_uvs(mesh: &D3m, offset: Vec2) -> Vec<[f32; 2]> {
    mesh.vertices
        .iter()
        .map(|v| [v.uv[0] + offset.x, v.uv[1] + offset.y])
        .collect()
}

fn update_element_mesh(out: &mut Mesh, mesh: &D3m, state: &ElementState) {
    out.insert_attribute(Mesh::ATTRIBUTE_UV_0, offset_uvs(mesh, state.uv_offset));
    if let Some(VertexAttributeValues::Float32x4(factors)) =
        out.attribute_mut(Mesh::ATTRIBUTE_TANGENT)
    {
        factors.fill(state.factor);
    }
}

mod draw {
    use super::*;
    use crate::area_effect_indicator::{AreaEffectDisplay, AreaEffectPreview};
    use kuluu_render_core::dat_root::SharedDatRoot;
    use kuluu_render_effects::ffxi_particle_material::FfxiParticleMaterial;
    use kuluu_render_effects::particle_sim::D3mDrawPath;

    struct Loaded {
        range: (KindData, Vec<Handle<Image>>),
        ground: (KindData, Vec<Handle<Image>>),
    }

    /// The cursor effect, read on the first cursor. `Some(None)` after a failed read.
    #[derive(Resource, Default)]
    pub struct CursorEffect(Option<Option<Loaded>>);

    fn load(root: &DatRoot, images: &mut Assets<Image>) -> Option<Loaded> {
        let location = root.resolve(CURSOR_FILE_ID).ok()?;
        let bytes = std::fs::read(location.path_under(root)).ok()?;
        let mut kind = |routine| -> Option<(KindData, Vec<Handle<Image>>)> {
            let data = read_kind(&bytes, routine)?;
            let textures = data
                .layers
                .iter()
                .map(|l| {
                    images.add(kuluu_render_gfx::dat_d3m::decoded_texture_to_image(
                        &l.texture,
                    ))
                })
                .collect();
            Some((data, textures))
        };
        Some(Loaded {
            range: kind(RANGE_ROUTINE)?,
            ground: kind(GROUND_ROUTINE)?,
        })
    }

    /// One drawn element: the generator it came from and its emission number.
    #[derive(Component, Clone, Copy, PartialEq, Eq)]
    pub struct CursorElement {
        ground: bool,
        layer: usize,
        emission: u32,
    }

    pub fn draw_indicator_system(
        display: Res<AreaEffectDisplay>,
        preview: Res<AreaEffectPreview>,
        root: Option<Res<SharedDatRoot>>,
        mut effect: ResMut<CursorEffect>,
        mut commands: Commands,
        mut images: ResMut<Assets<Image>>,
        mut meshes: ResMut<Assets<Mesh>>,
        materials: Option<ResMut<Assets<FfxiParticleMaterial>>>,
        mut drawn: Query<(Entity, &CursorElement, &mut Transform, &Mesh3d)>,
    ) {
        let shown = preview.spell.is_some() && display.0;
        if shown && effect.0.is_none() {
            if let Some(root) = root.as_ref().and_then(|r| r.0.as_deref()) {
                let loaded = load(root, &mut images);
                if loaded.is_none() {
                    warn!("area cursor: DAT file {CURSOR_FILE_ID} did not read");
                }
                effect.0 = Some(loaded);
            }
        }
        let loaded = effect.0.as_ref().and_then(Option::as_ref);
        let (Some(loaded), Some(mut materials), true) = (loaded, materials, shown) else {
            for (entity, ..) in &drawn {
                commands.entity(entity).despawn();
            }
            return;
        };
        let (kind, textures) = if preview.ground {
            &loaded.ground
        } else {
            &loaded.range
        };
        let age = preview.age * FRAMES_PER_SECOND;
        let center = Vec3::new(preview.center.x, preview.ground_y, preview.center.y);
        let actor = actor_scale(preview.radius, preview.ground);
        let mut live = Vec::new();
        for (index, layer) in kind.layers.iter().enumerate() {
            let life = layer.def.max_life_frames;
            for (emission, frames_old) in
                live_elements(age, layer.born_frame, kind.period_frames, life)
            {
                let state = element_state(layer, frames_old);
                let [x, y, z] = layer.def.base_position;
                let transform = Transform {
                    translation: center + Vec3::new(x, -y, -z),
                    rotation: Quat::from_rotation_y(element_yaw(&layer.def, emission)),
                    scale: actor * state.scale,
                };
                let key = CursorElement {
                    ground: preview.ground,
                    layer: index,
                    emission,
                };
                live.push(key);
                if let Some((_, _, mut held, mesh)) = drawn.iter_mut().find(|(_, k, ..)| **k == key)
                {
                    *held = transform;
                    if let Some(mut slot) = meshes.get_mut(&mesh.0) {
                        update_element_mesh(&mut slot, &layer.mesh, &state);
                    }
                    continue;
                }
                let material = FfxiParticleMaterial::for_def(
                    &layer.def,
                    Some(textures[index].clone()),
                    layer.dat_offset,
                    D3mDrawPath::D3m,
                );
                commands.spawn((
                    key,
                    transform,
                    Mesh3d(meshes.add(element_mesh(&layer.mesh, &state))),
                    MeshMaterial3d(materials.add(material)),
                    bevy::light::NotShadowCaster,
                    bevy::light::NotShadowReceiver,
                ));
            }
        }
        for (entity, key, ..) in &drawn {
            if !live.contains(key) {
                commands.entity(entity).despawn();
            }
        }
    }
}

pub(super) use draw::{draw_indicator_system, CursorEffect};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_actor_grows_taller_with_its_radius() {
        assert_eq!(actor_scale(10.0, false), Vec3::new(10.0, 2.5, 10.0));
        assert_eq!(actor_scale(6.0, true), Vec3::new(6.0, 1.0, 6.0));
    }

    #[test]
    fn a_second_long_loop_overlaps_two_elements_of_a_two_second_life() {
        assert_eq!(live_elements(10.0, 18, 60, 120.0), []);
        assert_eq!(live_elements(18.0, 18, 60, 120.0), [(0, 0.0)]);
        assert_eq!(live_elements(100.0, 18, 60, 120.0), [(1, 22.0), (0, 82.0)]);
        assert_eq!(live_elements(140.0, 18, 60, 120.0), [(2, 2.0), (1, 62.0)]);
    }

    fn installed() -> Vec<u8> {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .expect("open DAT root");
        let location = root.resolve(CURSOR_FILE_ID).expect("resolve 52743");
        std::fs::read(location.path_under(&root)).expect("read 52743")
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with DAT file 52743"]
    fn the_range_routine_draws_two_walls_and_then_the_disc() {
        let kind = read_kind(&installed(), RANGE_ROUTINE).expect("clp0");
        assert_eq!(kind.period_frames, 60);
        let born: Vec<(u32, [u8; 4])> = kind
            .layers
            .iter()
            .map(|l| (l.born_frame, l.def.mesh_id))
            .collect();
        assert_eq!(born, [(0, *b"cla0"), (0, *b"cla1"), (18, *b"dsc0")]);
        for layer in &kind.layers {
            assert_eq!(layer.def.max_life_frames, 120.0);
            let [x, y, z] = layer.def.base_position;
            assert_eq!((x, z), (0.0, 0.0));
            assert!((y + 0.8).abs() < 1e-5, "{y}");
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with DAT file 52743"]
    fn the_disc_is_a_ring_shaped_wave_that_reaches_the_radius_and_fades() {
        let kind = read_kind(&installed(), RANGE_ROUTINE).expect("clp0");
        let disc = &kind.layers[2];
        let inner = disc
            .mesh
            .vertices
            .iter()
            .map(|v| v.pos[0].hypot(v.pos[2]))
            .fold(f32::MAX, f32::min);
        assert!(
            (inner - 0.364).abs() < 0.001,
            "clear in the middle: {inner}"
        );
        let born = element_state(disc, 0.0);
        assert!((born.scale.x - 0.2).abs() < 1e-5, "{}", born.scale.x);
        assert_eq!(born.factor[3], 0.0);
        let full = element_state(disc, 61.0);
        assert!((full.scale.x - 1.0).abs() < 0.01);
        assert!((full.factor[3] - 0.30).abs() < 0.01);
        assert!(element_state(disc, 119.0).factor[3] < 0.01);
    }
}
