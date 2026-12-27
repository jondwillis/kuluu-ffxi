#![cfg(not(target_arch = "wasm32"))]

//! Sway of vegetation placements: the zone MMB sections that carry a per-vertex
//! displacement (vertex-blend sections, stride 48).
//!
//! The pinned client bakes `N` position streams per such mesh, `base + delta * i/(N-1)`,
//! and binds one stream per placement and frame. The stream index is
//! `trunc((N-1) * weight)`. Each placement owns a phase in `0..300` that advances with
//! game time. `weight = max(0, 1 - curve(phase / 300))`, where the curve is one random
//! keyframe track of `weat/<weather>/kfrm`, or of `mode/kfrm` when the weather ships
//! none. At the end of a cycle the phase wraps and a curve is drawn again. A placement
//! without any curve keeps its base positions.
//!
//! The curves follow the zone's weather set, not the requested weather. A zone that ships
//! neither `weat/<weather>` nor the `suny` fallback shows no weather set, and its
//! vegetation stays still. Beaucedine Glacier has no `fine` or `suny` set. In fine weather
//! the reference trees stay still there, and in gloom (`fogd`) they sway.
//!
//! `N` follows the Environment Animation setting: 16 at the default Normal.
//! The phase advances at the retail frame rate. Observation of the reference confirms
//! that rate only through the paired Valkurm trial recorded on the owning Bead.

use std::sync::Arc;
use std::task::Poll;

use bevy::mesh::MeshVertexAttribute;
use bevy::prelude::*;
use bevy::render::render_resource::VertexFormat;
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::particle_gen::KeyFrameTrack;
use ffxi_dat::weather::{find_weat_set, weather_type_id_or_default, WeatherTypeId};
use ffxi_dat::ChunkKind;

use crate::ffxi_zone_material::{FfxiZoneMaterial, ZoneMaterialTouched};
use crate::weather_transition::{WeatherTransition, WeatherTransitionSet};
use crate::zone_dat::{MainThreadWork, ZoneDatSet, ZoneDats};
use kuluu_render_core::frame_clock::RETAIL_FPS;

/// Per-vertex displacement of a vertex-blend section, read by `zone_ffxi.wesl` at
/// location 4 when the material key sets `vertex_blend`.
pub const ZONE_BLEND_DELTA: MeshVertexAttribute =
    MeshVertexAttribute::new("Zone_Blend_Delta", 0x5a42_4c44, VertexFormat::Float32x3);

/// Stream count at Environment Animation = Normal.
pub const BLEND_STREAM_COUNT: u32 = 16;

const PHASE_PERIOD: f32 = 300.0;
const MAX_CURVES: usize = 32;

/// Per-placement sway state, on the mesh child that draws a vertex-blend section.
#[derive(Component, Debug, Clone)]
pub struct VegetationSway {
    phase: f32,
    curve: Option<usize>,
    rng: u32,
    /// The material and blend factor last written, so an unchanged factor costs no
    /// asset lookup. Each swaying placement owns its material.
    written: Option<(AssetId<FfxiZoneMaterial>, f32)>,
}

impl VegetationSway {
    /// `seed` spreads the placements over the cycle; the reference draws a random start.
    pub fn new(seed: u32) -> Self {
        let mut s = Self {
            phase: 0.0,
            curve: None,
            rng: seed | 1,
            written: None,
        };
        s.phase = (s.next_rand() % PHASE_PERIOD as u32) as f32;
        s
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }
}

/// The curves of the weather the zone currently shows.
#[derive(Resource, Default)]
pub struct SwayCurves {
    key: Option<(u32, WeatherTypeId)>,
    tracks: Vec<Arc<KeyFrameTrack>>,
}

/// Blend factor `trunc((N-1) * weight) / (N-1)` for a curve sample, or 0 with no curve.
pub fn blend_factor(sample: Option<f32>) -> f32 {
    let Some(sample) = sample else {
        return 0.0;
    };
    let weight = (1.0 - sample).clamp(0.0, 1.0);
    let steps = (BLEND_STREAM_COUNT - 1) as f32;
    (steps * weight).trunc() / steps
}

fn kfrm_tracks(dir: &ChunkNode) -> Vec<Arc<KeyFrameTrack>> {
    dir.children
        .iter()
        .find(|c| c.chunk.kind == ChunkKind::Rmp as u8 && c.chunk.name == *b"kfrm")
        .map(|kfrm| {
            kfrm.children
                .iter()
                .filter(|c| c.chunk.kind == ChunkKind::KeyFrame as u8)
                .take(MAX_CURVES)
                .map(|c| Arc::new(KeyFrameTrack::parse(c.chunk.data)))
                .collect()
        })
        .unwrap_or_default()
}

fn find_dir<'a>(node: &'a ChunkNode<'a>, name: [u8; 4]) -> Option<&'a ChunkNode<'a>> {
    node.children
        .iter()
        .filter(|c| c.chunk.kind == ChunkKind::Rmp as u8)
        .find_map(|c| {
            if c.chunk.name == name {
                Some(c)
            } else {
                find_dir(c, name)
            }
        })
}

/// The sway curves a zone DAT offers for `weather`: the weather set's own `kfrm`
/// directory first, then the zone-wide `mode/kfrm`. None when the zone ships no set
/// for `weather` or its `suny` fallback.
pub fn zone_sway_curves(dat: &[u8], weather: WeatherTypeId) -> Vec<Arc<KeyFrameTrack>> {
    let tree = walk_tree(dat);
    let Some(set) = find_weat_set(&tree, weather) else {
        return Vec::new();
    };
    let own = kfrm_tracks(set.dir);
    if !own.is_empty() {
        return own;
    }
    find_dir(&tree, *b"mode")
        .map(kfrm_tracks)
        .unwrap_or_default()
}

fn load_sway_curves(
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    transition: Res<WeatherTransition>,
    dats: Res<ZoneDats>,
    mut curves: ResMut<SwayCurves>,
) {
    let Some(file_id) = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot)
    else {
        curves.key = None;
        curves.tracks.clear();
        return;
    };
    let weather = weather_type_id_or_default(None);
    let weather = transition.to().unwrap_or(weather);
    if curves.key == Some((file_id, weather)) {
        return;
    }
    let Poll::Ready(dat) = dats.poll(Some(file_id)) else {
        curves.key = None;
        curves.tracks.clear();
        return;
    };
    let _work = MainThreadWork::start("sway_curves", Some(file_id));
    curves.key = Some((file_id, weather));
    curves.tracks = dat
        .map(|dat| zone_sway_curves(dat.bytes(), weather))
        .unwrap_or_default();
}

fn drive_vegetation_sway(
    time: Res<Time>,
    curves: Res<SwayCurves>,
    mut materials: ResMut<Assets<FfxiZoneMaterial>>,
    mut touched: ResMut<ZoneMaterialTouched>,
    mut placements: Query<(&mut VegetationSway, &MeshMaterial3d<FfxiZoneMaterial>)>,
) {
    let advance = time.delta_secs() * RETAIL_FPS;
    for (mut sway, mat) in &mut placements {
        sway.phase += advance;
        let stale = sway.curve.is_some_and(|i| i >= curves.tracks.len());
        if sway.phase >= PHASE_PERIOD
            || stale
            || (sway.curve.is_none() && !curves.tracks.is_empty())
        {
            if sway.phase >= PHASE_PERIOD {
                sway.phase -= PHASE_PERIOD;
            }
            sway.curve = if curves.tracks.is_empty() {
                None
            } else {
                Some(sway.next_rand() as usize % curves.tracks.len())
            };
        }
        let sample = sway
            .curve
            .and_then(|i| curves.tracks.get(i))
            .map(|track| track.sample(sway.phase / PHASE_PERIOD));
        let factor = blend_factor(sample);
        let id = mat.0.id();
        if sway.written == Some((id, factor)) {
            continue;
        }
        // get_mut_untracked: the factor reaches the GPU through the persistent uv buffer.
        if let Some(material) = materials.get_mut_untracked(id) {
            if material.uv_offset.z != factor {
                material.uv_offset.z = factor;
                touched.mark(id);
            }
            sway.written = Some((id, factor));
        }
    }
}

pub struct ZoneVegetationSwayPlugin;

impl Plugin for ZoneVegetationSwayPlugin {
    fn build(&self, app: &mut App) {
        crate::zone_dat::require_zone_dats(app);
        app.init_resource::<SwayCurves>().add_systems(
            Update,
            (load_sway_curves, drive_vegetation_sway)
                .chain()
                .after(ZoneDatSet)
                .after(WeatherTransitionSet),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unchanged_blend_factor_leaves_the_materials_untouched() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SwayCurves>()
            .init_resource::<ZoneMaterialTouched>()
            .init_resource::<Assets<FfxiZoneMaterial>>()
            .add_systems(Update, drive_vegetation_sway);
        let material = app
            .world_mut()
            .resource_mut::<Assets<FfxiZoneMaterial>>()
            .add(FfxiZoneMaterial::new(
                None,
                crate::skinned_ffxi_material::FfxiMaterialFlags { flags: Vec4::ZERO },
                Vec4::ONE,
                Vec4::new(0.0, 0.0, 0.5, 0.0),
                AlphaMode::Opaque,
                crate::ffxi_zone_material::FfxiZoneMaterialKey::default(),
            ));
        app.world_mut()
            .spawn((VegetationSway::new(1), MeshMaterial3d(material.clone())));

        app.update();
        let written = app
            .world()
            .resource::<Assets<FfxiZoneMaterial>>()
            .get(&material)
            .unwrap()
            .uv_offset
            .z;
        assert_eq!(written, 0.0);

        let tick = app
            .world()
            .resource_ref::<Assets<FfxiZoneMaterial>>()
            .last_changed();
        app.update();
        assert_eq!(
            app.world()
                .resource_ref::<Assets<FfxiZoneMaterial>>()
                .last_changed(),
            tick
        );
    }

    #[test]
    fn rest_pose_is_the_full_stream_and_no_curve_is_base() {
        assert_eq!(blend_factor(Some(0.0)), 1.0);
        assert_eq!(blend_factor(None), 0.0);
    }

    // Beaucedine Glacier (zone 111) ships `weat/bliz/kfrm`, a `fogd` set without `kfrm`,
    // `mode/kfrm`, and no `fine` or `suny` set.
    #[test]
    fn beaucedine_curves_follow_the_shipped_weather_set() {
        const BEAUCEDINE: u16 = 111;
        let Ok(root) = ffxi_dat::DatRoot::from_env_or_default() else {
            eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
            return;
        };
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(BEAUCEDINE)
            .expect("zone 111 has an MZB file id");
        let Ok(location) = root.resolve(file_id) else {
            eprintln!("skipping: zone {BEAUCEDINE} DAT not installed");
            return;
        };
        let bytes = std::fs::read(location.path_under(&root)).expect("read Beaucedine DAT");
        let tree = walk_tree(&bytes);
        let mode = kfrm_tracks(find_dir(&tree, *b"mode").expect("mode directory"));
        assert_eq!(mode.len(), 1);

        assert!(zone_sway_curves(&bytes, *b"fine").is_empty());
        assert!(zone_sway_curves(&bytes, *b"suny").is_empty());
        let gloom = zone_sway_curves(&bytes, *b"fogd");
        assert_eq!(gloom.len(), 1);
        assert_eq!(gloom[0].points, mode[0].points);
        let blizzards = zone_sway_curves(&bytes, *b"bliz");
        assert_eq!(blizzards.len(), 1);
        assert_ne!(blizzards[0].points, mode[0].points);
    }

    #[test]
    fn peak_sample_quantises_to_a_stream_step() {
        // weight 0.42 -> trunc(15 * 0.42) = 6 -> 6/15.
        assert!((blend_factor(Some(0.58)) - 6.0 / 15.0).abs() < 1e-6);
        assert_eq!(blend_factor(Some(1.5)), 0.0);
    }
}
