#![cfg(not(target_arch = "wasm32"))]

use std::collections::hash_map::Entry;
use std::fs;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::ScheduleSystem;
use bevy::image::Image;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use ffxi_dat::mmb::{parse_models, MmbHeader};
use ffxi_dat::texture::{decode_texture, DecodedTexture};
use ffxi_dat::{mmb, walk, ChunkKind, DatRoot};

use crate::ffxi_zone_material::FfxiZoneMaterial;
use crate::zone_texture::decoded_texture_to_image;
use kuluu_render_core::graphics_settings::GraphicsSettings;
use kuluu_render_core::schedule_sets::{zone_load_sets, ZoneLoadSet};
use kuluu_render_core::target_state::TrackedEntities;

#[derive(Component)]
pub struct MmbOverlay;

/// Source DAT for a streamed zone placement, retained for scene provenance.
#[derive(Component, Debug, Clone, Copy)]
pub struct ZoneModelSource(pub u32);

#[derive(Resource, Default)]
pub struct MmbHandleCache {
    pub mesh: std::collections::HashMap<(u32, usize, usize), bevy::asset::Handle<Mesh>>,
    pub material: std::collections::HashMap<
        (
            u32,
            usize,
            usize,
            bool,
            crate::ffxi_zone_material::ZoneLightBindings,
            u32,
        ),
        bevy::asset::Handle<FfxiZoneMaterial>,
    >,
}

#[derive(Resource, Default)]
pub struct MmbLoadQueue {
    pub pending: std::collections::VecDeque<LoadMmbRequest>,

    pub last_eval_pos: MmbLoadOrigins,

    pub budget_deferred: bool,

    /// The last pass left a placement inside its load radius undrawn, waiting on its parse
    /// or on the spawn budget.
    pub near_placements_waiting: bool,
}

// Below one yalm of movement the distance-sorted streaming order cannot
// meaningfully change; re-sorting the retained far queue every frame anyway
// measured 0.47ms steady-state in the 100-PC Jeuno capture (2026-07-31).
const MMB_REEVAL_MOVE_YALMS: f32 = 1.0;

fn mmb_repass_needed(
    new_events: bool,
    parse_completed: bool,
    budget_deferred: bool,
    draw_distance_changed: bool,
    last_eval: MmbLoadOrigins,
    now: MmbLoadOrigins,
) -> bool {
    if new_events || parse_completed || budget_deferred || draw_distance_changed {
        return true;
    }
    mmb_origin_moved(last_eval.player, now.player) || mmb_origin_moved(last_eval.view, now.view)
}

fn mmb_origin_moved(last_eval_pos: Option<Vec3>, pos: Option<Vec3>) -> bool {
    match (last_eval_pos, pos) {
        (Some(prev), Some(now)) => {
            prev.distance_squared(now) > MMB_REEVAL_MOVE_YALMS * MMB_REEVAL_MOVE_YALMS
        }
        (None, None) => false,
        _ => true,
    }
}

#[derive(Resource, Default)]
pub struct MmbParseCache {
    pub by_asset: std::collections::HashMap<(u32, usize), Option<LoadedMmb>>,
}

/// Release the decoded texels every cached chunk of `file_id` holds, once that
/// file's `MmbTexPools` entry owns the uploaded handles. A file's Img chunks are
/// collected into *every* chunk's `LoadedMmb`, so the cache otherwise keeps one
/// full copy of the file's texture set per cached chunk index.
fn drop_pooled_textures(cache: &mut MmbParseCache, file_id: u32) {
    for ((fid, _), entry) in cache.by_asset.iter_mut() {
        if *fid != file_id {
            continue;
        }
        if let Some(loaded) = entry {
            loaded.textures = Vec::new();
        }
    }
}

#[derive(Resource, Default)]
pub struct MmbLoadInFlight {
    pub tasks: std::collections::HashMap<(u32, usize), Task<Option<LoadedMmb>>>,
}

/// One file's uploaded textures: by local name, and the first one in file order.
pub type MmbTexPool = (
    std::collections::HashMap<String, Handle<Image>>,
    Option<Handle<Image>>,
);

#[derive(Resource, Default)]
pub struct MmbTexPools {
    pub by_file: std::collections::HashMap<u32, MmbTexPool>,
}

fn pool_textures(
    textures: &[NamedTexture],
    quality: crate::zone_texture::TextureQuality,
    images: &mut Assets<Image>,
) -> MmbTexPool {
    let mut by_name = std::collections::HashMap::with_capacity(textures.len());
    let mut first: Option<Handle<Image>> = None;
    for nt in textures {
        let mut image = decoded_texture_to_image(&nt.texture, quality);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let handle = images.add(image);
        if first.is_none() {
            first = Some(handle.clone());
        }
        if !nt.name.is_empty() {
            by_name.insert(nt.name.clone(), handle);
        }
    }
    (by_name, first)
}

/// Last texture-filtering anisotropy applied to the pooled images, so the
/// live-apply system can skip redundant GPU re-uploads when an unrelated
/// graphics setting changes.
#[derive(Resource, Default)]
pub struct AppliedTextureFiltering {
    pub anisotropy: Option<u16>,
}

#[derive(Message, Debug, Clone, Copy)]
pub struct LoadMmbRequest {
    pub area_id: u32,
    pub light_bindings: crate::ffxi_zone_material::ZoneLightBindings,
    pub voyage_backdrop: bool,
    pub file_id: u32,
    pub chunk_idx: usize,

    pub world_pos: Vec3,
    pub entity_id: Option<u32>,

    /// Attaches the model under this entity instead of a tracked world
    /// entity or a new placement. The caller owns the entity; a request whose
    /// parent is gone by spawn time is dropped.
    pub parent: Option<Entity>,

    pub world_transform: Option<Mat4>,

    /// The zone placement's cull winding is reversed
    /// (`ffxi_dat::mzb::MmbPlacement::mirrored_winding`). False for every other model.
    pub mirrored_winding: bool,

    pub lod: Option<crate::dat_mzb::ZoneMeshLod>,

    pub door: Option<crate::zone_spawn_tags::ZoneDoorLeaf>,

    /// Zone block this placement belongs to, stamped on the spawned entity as
    /// [`crate::dat_mzb::ZoneBlockSlot`] so retiring an interior finds it.
    /// Ignored for entity-attached models, which no zone block owns.
    pub slot: u8,

    /// `MmbPlacement::sub_area_link`; 0 for everything that is not the exterior
    /// shell of an interior.
    pub sub_area_link: u32,
}

/// Keeps static placements out of the sun's shadow pass unless
/// `GraphicsSettings::zone_shadow_cast` opts them in. Runs on settings edits
/// only; the spawn path stamps new placements itself. Registered by
/// `EnhancedZoneShadowCastPlugin`: without it, placements keep the spawn stamp.
pub fn apply_zone_shadow_cast(
    settings: Res<GraphicsSettings>,
    mut commands: Commands,
    q: Query<
        (Entity, Has<bevy::light::NotShadowCaster>),
        (
            With<MmbOverlay>,
            With<kuluu_render_core::components::CameraOccluder>,
        ),
    >,
) {
    if !settings.is_changed() {
        return;
    }
    for (e, blocked) in &q {
        if settings.zone_shadow_cast == blocked {
            let mut ec = commands.entity(e);
            if blocked {
                ec.remove::<bevy::light::NotShadowCaster>();
            } else {
                ec.insert(bevy::light::NotShadowCaster);
            }
        }
    }
}

/// `drive_sub_area_activation` suppresses the doorway shell's collision and only
/// *writes* the replacement `LoadMzbRequest`; nothing is in flight until
/// `kick_load_mzb_tasks` reads it. Split across schedule runs, that leaves a
/// frame with the floor gone and `LoadMzbInFlight::any_pending()` false — the
/// gate `kuluu::view_native::input::ground_recovery_candidate` reads before
/// recovering the player upward (kuluu-oubj). The [`zone_load_sets`] chain orders the
/// two; `sub_area_activation::doorway_tests` drives them with that chain.
pub fn zone_load_dispatch_systems() -> ScheduleConfigs<ScheduleSystem> {
    (
        crate::sub_area_activation::drive_sub_area_activation.in_set(ZoneLoadSet::Activate),
        crate::dat_mzb::kick_load_mzb_tasks.in_set(ZoneLoadSet::Meshes),
    )
        .into_configs()
}

pub struct DatOverlayPlugin;

impl Plugin for DatOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(crate::gpu_assets::GpuAssetResidencyPlugin);
        app.add_message::<LoadMmbRequest>()
            .add_message::<crate::dat_mzb::LoadMzbRequest>()
            .add_message::<crate::sub_area_activation::SubAreaChanged>()
            .add_message::<crate::sub_area_activation::SetSubArea>()
            .init_resource::<crate::sub_area_activation::SubAreaActivation>()
            .init_resource::<MmbHandleCache>()
            .init_resource::<MmbLoadQueue>()
            .init_resource::<MmbParseCache>()
            .init_resource::<MmbLoadInFlight>()
            .init_resource::<MmbTexPools>()
            .init_resource::<AppliedTextureFiltering>()
            .init_resource::<crate::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<crate::dat_mzb::DrawDistance>()
            .init_resource::<crate::dat_mzb::ClippingPlane>()
            .init_resource::<crate::dat_mzb::MzbCollisionGeometry>()
            .init_resource::<crate::dat_mzb::ActiveZoneVisibility>()
            .init_resource::<crate::dat_mzb::ZoneAreaMap>()
            .init_resource::<crate::dat_mzb::ZoneChunkLightMap>()
            .init_resource::<crate::dat_mzb::LoadMzbInFlight>()
            .init_resource::<crate::dat_mzb::ZoneGeomCache>()
            .init_resource::<crate::zone_lod_readout::ZoneLodReadout>()
            .init_resource::<kuluu_render_core::dat_root::ActorDatRoot>()
            .init_resource::<kuluu_render_core::view_camera::SelfBodyFade>()
            .configure_sets(Update, zone_load_sets())
            .add_systems(
                Update,
                (
                    crate::dat_mzb::auto_load_zone_geometry_system.in_set(ZoneLoadSet::Activate),
                    zone_load_dispatch_systems(),
                    (
                        crate::dat_mzb::poll_load_mzb_tasks,
                        process_load_mmb_requests,
                    )
                        .chain()
                        .in_set(ZoneLoadSet::Meshes),
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    crate::dat_mzb::resolve_draw_distance,
                    crate::dat_mzb::cull_entities_by_distance,
                    (
                        crate::dat_mzb::update_active_zone_visibility,
                        crate::dat_mzb::select_zone_mmb_lod,
                    )
                        .chain(),
                    crate::zone_lod_readout::report_zone_lod
                        .after(crate::dat_mzb::select_zone_mmb_lod),
                    crate::dat_mzb::apply_sub_area_shell_visibility,
                    crate::dat_mzb::apply_zone_geom_visibility,
                    crate::dat_mzb::build_zone_debug_meshes,
                ),
            );
    }
}

pub struct MmbSubMesh {
    pub variant_name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// See [`mmb::MmbModel::camera_indices`].
    pub camera_faces: Option<std::sync::Arc<[u32]>>,

    pub blending: u16,
    /// Per-vertex blend displacement of a vertex-blend section; `None` for plain sections.
    pub blend_deltas: Option<Vec<[f32; 3]>>,
}

#[derive(Debug, Clone)]
pub struct NamedTexture {
    pub name: String,
    pub texture: DecodedTexture,
}

pub struct LoadedMmb {
    pub submeshes: Vec<MmbSubMesh>,
    pub textures: Vec<NamedTexture>,

    pub asset_name: String,

    /// Header bytes 16..32 (XIM's section `name`). A leading '_' selects the
    /// alpha-tested cutout render mode for this model's submeshes.
    pub zone_mesh_name: String,
}

fn named_textures(chunks: &[ffxi_dat::Chunk<'_>]) -> Vec<NamedTexture> {
    chunks
        .iter()
        .filter(|c| ChunkKind::from_u8(c.kind) == Some(ChunkKind::Img))
        .filter_map(|c| {
            let texture = decode_texture(c.data).ok()?;
            let name = ffxi_dat::texture::extract_texture_name(c.data).unwrap_or_default();
            Some(NamedTexture { name, texture })
        })
        .collect()
}

fn load_file_textures(root: &DatRoot, file_id: u32) -> Result<Vec<NamedTexture>, String> {
    let location = root
        .resolve(file_id)
        .map_err(|e| format!("resolve({file_id}): {e}"))?;
    let path = location.path_under(root);
    let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let chunks: Vec<_> = walk(&bytes).filter_map(Result::ok).collect();
    Ok(named_textures(&chunks))
}

pub fn load_mmb(root: &DatRoot, file_id: u32, chunk_idx: usize) -> Result<LoadedMmb, String> {
    let location = root
        .resolve(file_id)
        .map_err(|e| format!("resolve({file_id}): {e}"))?;
    let path = location.path_under(root);
    let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;

    let chunks: Vec<_> = walk(&bytes).filter_map(Result::ok).collect();
    let chunk = chunks.get(chunk_idx).ok_or_else(|| {
        format!(
            "file has {} chunks, idx {chunk_idx} out of range",
            chunks.len()
        )
    })?;
    if ChunkKind::from_u8(chunk.kind) != Some(ChunkKind::Mmb) {
        return Err(format!(
            "chunk {chunk_idx} kind={:#x} ({:?}), not an MMB",
            chunk.kind,
            ChunkKind::label(chunk.kind),
        ));
    }

    let decrypted = mmb::decrypt(chunk.data).map_err(|e| format!("decrypt: {e}"))?;
    let header = MmbHeader::parse(&decrypted).map_err(|e| format!("header parse: {e}"))?;

    let models = parse_models(&decrypted);

    let textures = named_textures(&chunks);

    let mut out = Vec::with_capacity(models.len());
    for m in &models {
        if m.vertices.is_empty() || m.indices.is_empty() {
            continue;
        }

        const COORD_SANE_LIMIT: f32 = 10_000.0;
        if m.vertices.iter().any(|v| {
            v.pos
                .iter()
                .any(|c| !c.is_finite() || c.abs() > COORD_SANE_LIMIT)
        }) {
            continue;
        }
        let positions: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.pos).collect();
        let normals: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.normal).collect();
        let uvs: Vec<[f32; 2]> = m.vertices.iter().map(|v| v.uv).collect();

        let colors: Vec<[f32; 4]> = m
            .vertices
            .iter()
            .map(|v| mmb::vertex_color_to_linear(v.rgba))
            .collect();

        let vert_count = m.vertices.len() as u16;
        let in_range = |indices: &[u16]| -> Vec<u32> {
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|t| t[0] < vert_count && t[1] < vert_count && t[2] < vert_count)
                .flat_map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
                .collect()
        };
        let indices = in_range(&m.indices);
        if indices.is_empty() {
            continue;
        }
        out.push(MmbSubMesh {
            variant_name: m.texture_name.clone(),
            positions,
            normals,
            uvs,
            colors,
            indices,
            camera_faces: m
                .camera_indices
                .as_deref()
                .map(|indices| in_range(indices).into()),
            blending: m.blending,
            blend_deltas: m
                .vertex_blend_enabled
                .then(|| m.vertices.iter().map(|v| v.delta).collect()),
        });
    }

    let asset_name = header.asset_name_str().trim().to_string();
    // XIM (`ZoneMeshSection.kt`): the model name at header bytes 16..32 is the
    // alpha-test selector — a leading '_' marks a cutout (foliage) model.
    let zone_mesh_name = header.zone_mesh_name();
    Ok(LoadedMmb {
        submeshes: out,
        textures,
        asset_name,
        zone_mesh_name,
    })
}

fn is_zone_placement(req: &LoadMmbRequest) -> bool {
    req.entity_id.is_none() && req.world_transform.is_some()
}

fn mmb_dist_sq_xz(req: &LoadMmbRequest, self_pos: Vec3) -> f32 {
    if req.voyage_backdrop {
        return 0.0;
    }
    let p = req
        .world_transform
        .map(|m| m.w_axis.truncate())
        .unwrap_or(req.world_pos);
    let dx = p.x - self_pos.x;
    let dz = p.z - self_pos.z;
    dx * dx + dz * dz
}

/// The distances that keep a zone placement queued until the player nears it.
#[derive(Debug, Clone, Copy)]
struct MmbLoadRadii {
    /// Squared load radius for placements culled on the zone draw distance.
    draw_distance_sq: f32,
    /// The draw-distance setting that scales a LOD-flagged placement's far distance.
    draw_scale: f32,
}

impl MmbLoadRadii {
    fn new(draw_world: f32, draw_scale: f32) -> Self {
        let radius = draw_world * crate::dat_mzb::MMB_LOAD_DISTANCE_MARGIN;
        Self {
            draw_distance_sq: radius * radius,
            draw_scale,
        }
    }

    /// Squared load radius for one placement. A LOD-flagged placement is culled on its
    /// own far distance rather than the zone draw distance, so it loads within that.
    fn radius_sq(&self, req: &LoadMmbRequest) -> f32 {
        match req.lod {
            Some(lod) if lod.uses_lod_rendering => {
                let margin = crate::dat_mzb::MMB_LOAD_DISTANCE_MARGIN;
                self.draw_scale * lod.thresholds.far_sq * margin * margin
            }
            _ => self.draw_distance_sq,
        }
    }
}

/// The points placement loads are ordered and gated from: a placement loads when it is
/// inside its load radius of either one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MmbLoadOrigins {
    pub player: Option<Vec3>,
    pub view: Option<Vec3>,
}

impl MmbLoadOrigins {
    fn iter(self) -> impl Iterator<Item = Vec3> {
        self.player.into_iter().chain(self.view)
    }
}

/// An event camera can look far past the player's load radius, so the view camera is a
/// second origin while a cutscene runs. In free roam it is not one: for some frames at
/// zone-in its position is stale, and placements loaded around it stay loaded. An event
/// scene map holds placements in its own coordinates, so the player's zone position does
/// not count there.
fn mmb_load_origins(
    scene_map: bool,
    cutscene_active: bool,
    self_pos: Option<Vec3>,
    view_pos: Option<Vec3>,
) -> MmbLoadOrigins {
    if scene_map {
        MmbLoadOrigins {
            player: None,
            view: view_pos.or(self_pos),
        }
    } else {
        MmbLoadOrigins {
            player: self_pos,
            view: view_pos.filter(|_| cutscene_active),
        }
    }
}

/// Queue order: entity spawns first, then zone placements by distance over their own
/// load radius, from the nearer origin. A key above 1 lies outside that radius, as does
/// every later key. With no origin, nothing is gated.
fn mmb_load_order_key(req: &LoadMmbRequest, origins: MmbLoadOrigins, radii: MmbLoadRadii) -> f32 {
    if !is_zone_placement(req) {
        return -1.0;
    }
    let radius_sq = radii.radius_sq(req).max(f32::MIN_POSITIVE);
    origins
        .iter()
        .map(|origin| mmb_dist_sq_xz(req, origin) / radius_sq)
        .reduce(f32::min)
        .unwrap_or(0.0)
}

/// Where a model request attaches: its caller-owned parent, its tracked world
/// entity, or nowhere (a new placement).
#[derive(bevy::ecs::system::SystemParam)]
pub struct MmbParents<'w> {
    tracked: Res<'w, TrackedEntities>,
    entities: &'w bevy::ecs::entity::Entities,
}

impl MmbParents<'_> {
    /// `None` drops the request: its parent is gone, or its world entity is
    /// not tracked. `Some(None)` spawns a new placement root.
    fn resolve(&self, req: &LoadMmbRequest) -> Option<Option<Entity>> {
        match (req.parent, req.entity_id) {
            (Some(parent), _) => self.entities.contains(parent).then_some(Some(parent)),
            (None, Some(id)) => self.tracked.by_id.get(&id).map(|&e| Some(e)),
            (None, None) => Some(None),
        }
    }
}

/// How much model work one frame may take.
#[derive(Debug, PartialEq, Eq)]
struct MmbLoadPace {
    spawn_budget: usize,
    max_in_flight: usize,
}

impl MmbLoadPace {
    /// The small budget keeps frames even while the world shows. Behind the black overlay a long
    /// frame is unseen, and the overlay waits for the near models, so a small budget there only
    /// makes the black longer.
    fn new(world_hidden: bool) -> Self {
        if world_hidden {
            Self {
                spawn_budget: 1024,
                max_in_flight: 512,
            }
        } else {
            Self {
                spawn_budget: 96,
                max_in_flight: 64,
            }
        }
    }
}

pub fn process_load_mmb_requests(
    mut events: MessageReader<LoadMmbRequest>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FfxiZoneMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    parents: MmbParents,
    mut handle_cache: ResMut<MmbHandleCache>,
    mut queue: ResMut<MmbLoadQueue>,
    mut parse_cache: ResMut<MmbParseCache>,
    mut tex_pools_res: ResMut<MmbTexPools>,
    (settings, clipping): (
        crate::graphics::enhanced::GraphicsLevers,
        Option<Res<crate::dat_mzb::ClippingPlane>>,
    ),
    draw: Res<crate::dat_mzb::DrawDistance>,
    (self_q, view_q, scene, cutscene): (
        Query<&GlobalTransform, With<kuluu_render_core::components::IsSelf>>,
        Query<&GlobalTransform, With<kuluu_render_core::view_camera::ZoneViewCamera>>,
        Option<Res<kuluu_render_core::snapshot::SceneState>>,
        Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
    ),
    (mut in_flight, arrival): (
        ResMut<MmbLoadInFlight>,
        Option<Res<kuluu_render_core::zone_arrival::ZoneArrivalState>>,
    ),
    actor_root: Res<kuluu_render_core::dat_root::ActorDatRoot>,
) {
    let mut newly_parsed: Vec<((u32, usize), Option<LoadedMmb>)> = Vec::new();
    in_flight.tasks.retain(
        |asset, task| match future::block_on(future::poll_once(task)) {
            Some(result) => {
                newly_parsed.push((*asset, result));
                false
            }
            None => true,
        },
    );
    let parse_completed = !newly_parsed.is_empty();
    for (asset, mut result) in newly_parsed {
        if tex_pools_res.by_file.contains_key(&asset.0) {
            if let Some(loaded) = result.as_mut() {
                loaded.textures = Vec::new();
            }
        }
        parse_cache.by_asset.entry(asset).or_insert(result);
    }

    let pending_before = queue.pending.len();
    queue.pending.extend(events.read().copied());
    let new_events = queue.pending.len() != pending_before;
    if queue.pending.is_empty() {
        queue.near_placements_waiting = false;
        return;
    }

    let scene_map = scene
        .as_deref()
        .is_some_and(|s| s.snapshot.event_scene_zone.is_some());
    let origins = mmb_load_origins(
        scene_map,
        cutscene.is_some_and(|mode| mode.active),
        self_q.single().ok().map(|t| t.translation()),
        view_q.single().ok().map(|t| t.translation()),
    );
    if !mmb_repass_needed(
        new_events,
        parse_completed,
        queue.budget_deferred,
        draw.is_changed(),
        queue.last_eval_pos,
        origins,
    ) {
        return;
    }
    queue.last_eval_pos = origins;
    queue.budget_deferred = false;
    queue.near_placements_waiting = false;

    let radii = MmbLoadRadii::new(
        draw.world,
        settings.draw_distance_scale * clipping.map_or(1.0, |c| c.world),
    );
    if origins.iter().next().is_some() {
        queue.pending.make_contiguous().sort_by(|a, b| {
            mmb_load_order_key(a, origins, radii).total_cmp(&mmb_load_order_key(b, origins, radii))
        });
    }

    let mut mmb_logged: std::collections::HashSet<(u32, usize)> = std::collections::HashSet::new();

    let diag_file_id: Option<u32> = match std::env::var("FFXI_DIAG_ZONE_GEOM") {
        Ok(s) if s == "*" || s == "all" || s.eq_ignore_ascii_case("any") => Some(u32::MAX),
        Ok(s) => s.parse::<u32>().ok(),
        _ => None,
    };
    let mut diag_zero_submesh: std::collections::HashMap<u32, Vec<(usize, String)>> =
        std::collections::HashMap::new();
    let mut diag_loaded: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut diag_load_failed: std::collections::HashMap<u32, u32> =
        std::collections::HashMap::new();
    let diag_matches = |fid: u32| -> bool {
        match diag_file_id {
            Some(u32::MAX) => true,
            Some(want) => want == fid,
            None => false,
        }
    };

    const HEAVY: usize = 8;
    let pace = MmbLoadPace::new(arrival.is_some_and(|arrival| arrival.is_loading()));
    let mut spawned = 0usize;
    let mut newly_pooled: Vec<u32> = Vec::new();
    let mut retained: std::collections::VecDeque<LoadMmbRequest> =
        std::collections::VecDeque::with_capacity(queue.pending.len());

    while let Some(req) = queue.pending.pop_front() {
        if mmb_load_order_key(&req, origins, radii) > 1.0 {
            retained.push_back(req);
            retained.append(&mut queue.pending);
            break;
        }

        let asset = (req.file_id, req.chunk_idx);
        match parse_cache.by_asset.get(&asset) {
            Some(Some(loaded)) => {
                if diag_matches(req.file_id) {
                    *diag_loaded.entry(req.file_id).or_insert(0) += 1;
                }

                if loaded.submeshes.is_empty() {
                    if diag_matches(req.file_id) {
                        diag_zero_submesh
                            .entry(req.file_id)
                            .or_default()
                            .push((req.chunk_idx, loaded.asset_name.clone()));
                    }

                    if req.world_transform.is_none() {
                        push_system_msg(
                            &mut toasts,
                            format!(
                                "/load_mmb {} {}: 0 renderable sub-records",
                                req.file_id, req.chunk_idx,
                            ),
                        );
                    }
                    continue;
                }

                let pool_exists = tex_pools_res.by_file.contains_key(&req.file_id);
                let cost = if pool_exists { 1 } else { HEAVY };
                if spawned > 0 && spawned + cost > pace.spawn_budget {
                    queue.budget_deferred = true;
                    queue.near_placements_waiting |= is_zone_placement(&req);
                    retained.push_back(req);
                    continue;
                }
                spawned += cost;

                let texture_count = loaded.textures.len();
                let quality = settings.texture_quality();
                // A sub-area interior names textures that only its zone's DAT holds (Ru'Aun
                // Gardens floors), so the zone pool backs the interior's own.
                let zone_file = (req.slot == crate::dat_mzb::ZONE_SLOT_SUB_AREA)
                    .then(|| {
                        let snapshot = &scene.as_deref()?.snapshot;
                        kuluu_render_core::snapshot::effective_zone_file_id(snapshot)
                    })
                    .flatten()
                    .filter(|&zone_file| zone_file != req.file_id);
                if let (Some(zone_file), Some(root)) = (zone_file, actor_root.0.as_deref()) {
                    if let Entry::Vacant(slot) = tex_pools_res.by_file.entry(zone_file) {
                        match load_file_textures(root, zone_file) {
                            Ok(textures) => {
                                slot.insert(pool_textures(&textures, quality, &mut images));
                                newly_pooled.push(zone_file);
                            }
                            Err(e) => warn!("MMB: zone textures for an interior: {e}"),
                        }
                    }
                }
                tex_pools_res
                    .by_file
                    .entry(req.file_id)
                    .or_insert_with(|| pool_textures(&loaded.textures, quality, &mut images));
                let Some(pool) = tex_pools_res.by_file.get(&req.file_id) else {
                    continue;
                };
                let zone_by_name = zone_file
                    .and_then(|zone_file| tex_pools_res.by_file.get(&zone_file))
                    .map(|pool| &pool.0);
                let tex_by_name = &pool.0;
                let first_texture = pool.1.clone();
                if !pool_exists {
                    newly_pooled.push(req.file_id);
                }
                let texture_count = texture_count.max(tex_by_name.len());

                if tracing::enabled!(target: "kuluu_render::dat_mmb", tracing::Level::DEBUG)
                    && mmb_logged.insert((req.file_id, req.chunk_idx))
                {
                    let mut img_stats: Vec<(String, u8, u8)> = loaded
                        .textures
                        .iter()
                        .filter(|nt| !nt.name.is_empty())
                        .map(|nt| {
                            let (mut amin, mut amax) = (255u8, 0u8);
                            for px in nt.texture.rgba.as_chunks::<4>().0 {
                                amin = amin.min(px[3]);
                                amax = amax.max(px[3]);
                            }
                            (nt.name.clone(), amin, amax)
                        })
                        .collect();
                    img_stats.sort_by(|a, b| a.0.cmp(&b.0));
                    let img_names: Vec<String> = img_stats
                        .into_iter()
                        .map(|(n, amin, amax)| format!("{n} α[{amin}..{amax}]"))
                        .collect();
                    let mut requested: Vec<&str> = loaded
                        .submeshes
                        .iter()
                        .map(|s| s.variant_name.as_str())
                        .collect();
                    requested.sort_unstable();
                    requested.dedup();
                    let (matched, unmatched): (Vec<&str>, Vec<&str>) = requested
                        .iter()
                        .partition(|n| tex_by_name.contains_key(**n));

                    let mut blending_view: Vec<(String, u16)> = loaded
                        .submeshes
                        .iter()
                        .map(|s| (s.variant_name.clone(), s.blending))
                        .collect();
                    blending_view.sort_by(|a, b| a.0.cmp(&b.0));
                    let blending_strs: Vec<String> = blending_view
                        .into_iter()
                        .map(|(name, b)| format!("{name}:0x{b:04X}"))
                        .collect();
                    debug!(
                        target: "kuluu_render::dat_mmb",
                        file_id = req.file_id,
                        chunk_idx = req.chunk_idx,
                        asset = %loaded.asset_name,
                        mesh_name = %loaded.zone_mesh_name,
                        cutout = loaded.zone_mesh_name.starts_with('_'),
                        submesh_count = loaded.submeshes.len(),
                        img_count = tex_by_name.len(),
                        imgs = ?img_names,
                        matched = ?matched,
                        unmatched = ?unmatched,
                        blending = ?blending_strs,
                        first_fallback = first_texture.is_some(),
                        "MMB texture pool",
                    );
                }

                let Some(owner) = parents.resolve(&req) else {
                    continue;
                };
                let is_static_placement = req.entity_id.is_none();
                let parent = match owner {
                    Some(bevy_e) => {
                        commands.entity(bevy_e).remove::<Mesh3d>();
                        bevy_e
                    }
                    None => {
                        let parent_transform = match req.world_transform {
                            Some(m) => Transform::from_matrix(m),
                            None => Transform::from_translation(req.world_pos),
                        };
                        let is_zone_spawn =
                            req.entity_id.is_none() && req.world_transform.is_some();

                        let mut e = commands.spawn((
                            MmbOverlay,
                            kuluu_render_core::components::InGameEntity,
                            parent_transform,
                            Visibility::default(),
                        ));
                        if is_zone_spawn {
                            e.insert((
                                crate::dat_mzb::AutoMzbOverlay,
                                crate::dat_mzb::ZoneBlockSlot(req.slot),
                                ZoneModelSource(req.file_id),
                            ));
                            if req.sub_area_link != 0 {
                                e.insert(crate::dat_mzb::ZoneSubAreaLink(req.sub_area_link));
                            }
                        }
                        if req.voyage_backdrop {
                            e.insert(crate::zone_spawn_tags::VoyageBackdrop(
                                req.world_transform.unwrap_or(Mat4::IDENTITY),
                            ));
                        }
                        if let Some(lod) = req.lod {
                            e.insert(lod);
                        }
                        if let Some(door) = req.door {
                            e.insert(door);
                        }
                        e.id()
                    }
                };

                let n_subs = loaded.submeshes.len();
                for (sub_index, sub) in loaded.submeshes.iter().enumerate() {
                    let cache_key = (req.file_id, req.chunk_idx, sub_index);

                    let mesh_handle = handle_cache
                        .mesh
                        .entry(cache_key)
                        .or_insert_with(|| {
                            let mut mesh = Mesh::new(
                                PrimitiveTopology::TriangleList,
                                RenderAssetUsages::default(),
                            );
                            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, sub.positions.clone());
                            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, sub.normals.clone());
                            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, sub.uvs.clone());
                            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, sub.colors.clone());
                            if let Some(deltas) = &sub.blend_deltas {
                                mesh.insert_attribute(
                                    crate::zone_vegetation_sway::ZONE_BLEND_DELTA,
                                    deltas.clone(),
                                );
                            }
                            mesh.insert_indices(Indices::U32(sub.indices.clone()));
                            meshes.add(mesh)
                        })
                        .clone();

                    let variant_trimmed = sub.variant_name.trim();
                    let sub_texture =
                        submesh_texture(variant_trimmed, tex_by_name, zone_by_name, &first_texture);

                    let (alpha_mode, discard_threshold) = submesh_alpha_mode(
                        &loaded.zone_mesh_name,
                        sub.blending,
                        sub_texture.is_some(),
                    );
                    let has_texture = if sub_texture.is_some() { 1.0 } else { 0.0 };
                    let blend_flag = if matches!(alpha_mode, AlphaMode::Blend) {
                        1.0
                    } else {
                        0.0
                    };

                    // Render-state word -> pipeline key (cull / z-bias / depth
                    // write). See FfxiZoneMaterialKey and ffxi-dat MmbRenderState.
                    //
                    // FFXI winding is clockwise (D3D). Mirrored placements
                    // (ubiquitous for zone tiles) flip effective winding, so the
                    // front-face choice must ride the pipeline key per placement.
                    let rs = ffxi_dat::mmb::MmbRenderState::from_blending(sub.blending);
                    let mirrored = req.mirrored_winding;
                    let render_key = crate::ffxi_zone_material::FfxiZoneMaterialKey {
                        back_face_culling: rs.back_face_culling,
                        mirrored,
                        z_bias_level: rs.z_bias_level(),
                        depth_write: rs.depth_write(),
                        // Placed zone geometry is drawn by the ZoneRenderer, not off a
                        // generator, so it takes the single-MODULATE2X terrain chain.
                        generator_stage_chain: false,
                        sky_canopy: crate::ffxi_zone_material::SkyCanopyChain::Off,
                        vertex_blend: sub.blend_deltas.is_some(),
                    };

                    let new_material = || {
                        FfxiZoneMaterial::new(
                            sub_texture.clone(),
                            crate::skinned_ffxi_material::FfxiMaterialFlags {
                                flags: Vec4::new(
                                    has_texture,
                                    blend_flag,
                                    crate::ffxi_zone_material::ZONE_FLAG_FOGGED,
                                    discard_threshold,
                                ),
                            },
                            Vec4::ONE,
                            Vec4::ZERO,
                            alpha_mode,
                            render_key,
                        )
                        .with_light_bindings(req.light_bindings)
                        .with_area(req.area_id)
                        .with_sort_depth_bias(submesh_sort_bias(alpha_mode))
                    };
                    // A vertex-blend section sways per placement, so each placement owns
                    // its material and drives the blend factor through it.
                    let mat_handle = if sub.blend_deltas.is_some() {
                        materials.add(new_material())
                    } else {
                        handle_cache
                            .material
                            .entry((
                                cache_key.0,
                                cache_key.1,
                                cache_key.2,
                                mirrored,
                                req.light_bindings,
                                req.area_id,
                            ))
                            .or_insert_with(|| materials.add(new_material()))
                            .clone()
                    };

                    let mut child = commands.spawn((
                        MmbOverlay,
                        Mesh3d(mesh_handle),
                        MeshMaterial3d(mat_handle),
                        Transform::default(),
                        ChildOf(parent),
                    ));

                    if let Some(door) = req.door {
                        child.insert(crate::zone_spawn_tags::ZoneDoorMesh(door));
                    }

                    if sub.blend_deltas.is_some() {
                        let t = req
                            .world_transform
                            .map_or(req.world_pos, |m| m.w_axis.truncate());
                        let seed = t.x.to_bits()
                            ^ t.y.to_bits().rotate_left(11)
                            ^ t.z.to_bits().rotate_left(22)
                            ^ (sub_index as u32).wrapping_mul(0x9e37_79b9);
                        child.insert(crate::zone_vegetation_sway::VegetationSway::new(seed));
                    }

                    if is_static_placement {
                        if !settings.zone_shadow_cast() {
                            child.insert(bevy::light::NotShadowCaster);
                        }
                        child.insert((
                            kuluu_render_core::components::CameraOccluder,
                            // Static world geometry also renders to the minimap's
                            // offscreen top-down bake camera (RenderLayers::layer(
                            // MINIMAP_BAKE_LAYER)); actors/sky/weather stay on the
                            // default layer only, so the bake captures the zone.
                            bevy::camera::visibility::RenderLayers::default()
                                .with(kuluu_render_core::map_state::MINIMAP_BAKE_LAYER),
                        ));
                        if let Some(faces) = &sub.camera_faces {
                            child.insert(kuluu_render_core::components::CameraFaces(faces.clone()));
                        }
                    }

                    child.insert(mesh_debug_bundle(
                        kuluu_render_core::components::MmbDebugInfo {
                            file_id: req.file_id,
                            chunk_idx: req.chunk_idx,
                            sub_index,
                            asset_name: loaded.asset_name.clone(),
                            variant_name: sub.variant_name.trim().to_string(),
                        },
                    ));
                }

                let is_zone_spawn = req.entity_id.is_none() && req.world_transform.is_some();
                if !is_zone_spawn && req.parent.is_none() {
                    let where_ = match req.entity_id {
                        Some(id) => format!("on entity {id}"),
                        None => format!(
                            "at ({:.1}, {:.1}, {:.1})",
                            req.world_pos.x, req.world_pos.y, req.world_pos.z,
                        ),
                    };
                    let tex_note = match texture_count {
                        0 => " (no texture)".to_string(),
                        1 => " +1 texture".to_string(),
                        n => format!(" +{n} textures"),
                    };
                    push_system_msg(
                        &mut toasts,
                        format!(
                            "/load_mmb {} {}: spawned {n_subs} sub-mesh{} {where_}{tex_note}",
                            req.file_id,
                            req.chunk_idx,
                            if n_subs == 1 { "" } else { "es" },
                        ),
                    );
                }
            }
            Some(None) => {
                push_system_msg(
                    &mut toasts,
                    format!("/load_mmb {} {}: load failed", req.file_id, req.chunk_idx),
                );
                if diag_matches(req.file_id) {
                    *diag_load_failed.entry(req.file_id).or_insert(0) += 1;
                }
            }
            None => {
                if !in_flight.tasks.contains_key(&asset)
                    && in_flight.tasks.len() < pace.max_in_flight
                {
                    let pool = AsyncComputeTaskPool::get();
                    let (file_id, chunk_idx) = (req.file_id, req.chunk_idx);
                    let root_arc = actor_root.0.clone();
                    in_flight.tasks.insert(
                        asset,
                        pool.spawn(async move {
                            let root =
                                kuluu_render_core::dat_root::resolve_actor_root(root_arc).ok()?;
                            load_mmb(&root, file_id, chunk_idx).ok()
                        }),
                    );
                }
                queue.near_placements_waiting |= is_zone_placement(&req);
                retained.push_back(req);
            }
        }
    }
    queue.pending = retained;
    for file_id in newly_pooled {
        drop_pooled_textures(&mut parse_cache, file_id);
    }

    if diag_file_id.is_some() {
        for (fid, examples) in &diag_zero_submesh {
            if examples.is_empty() {
                continue;
            }
            let loaded = diag_loaded.get(fid).copied().unwrap_or(0);
            let load_failed = diag_load_failed.get(fid).copied().unwrap_or(0);
            let head: Vec<&(usize, String)> = examples.iter().take(20).collect();
            info!(
                target: "kuluu_render::dat_mmb::diag",
                file_id = *fid,
                loaded,
                load_failed,
                zero_submesh = examples.len(),
                "DIAG-zonegeom zero-submesh MMBs (chunk_idx, asset_name, top 20): {head:?}",
            );
        }

        for (fid, loaded) in &diag_loaded {
            if diag_zero_submesh
                .get(fid)
                .map(|v| !v.is_empty())
                .unwrap_or(false)
            {
                continue;
            }
            let load_failed = diag_load_failed.get(fid).copied().unwrap_or(0);
            info!(
                target: "kuluu_render::dat_mmb::diag",
                file_id = *fid,
                loaded = *loaded,
                load_failed,
                zero_submesh = 0,
                "DIAG-zonegeom MMB pass: all submeshes non-empty",
            );
        }
    }
}

/// The texture an MMB submesh samples. A submesh with no texture name draws
/// with no texture bound in the reference (kuluu-next-39d: the N San d'Oria
/// canal), so it gets none. A named one comes from its own file, then from the
/// zone DAT of a sub-area interior; only one found in neither borrows the file's
/// first texture.
fn submesh_texture(
    name: &str,
    by_name: &std::collections::HashMap<String, Handle<Image>>,
    zone_by_name: Option<&std::collections::HashMap<String, Handle<Image>>>,
    first: &Option<Handle<Image>>,
) -> Option<Handle<Image>> {
    if name.is_empty() {
        return None;
    }
    by_name
        .get(name)
        .or_else(|| zone_by_name?.get(name))
        .cloned()
        .or_else(|| first.clone())
}

/// Choose an MMB submesh's render mode, per XIM (`research/xim` ·
/// `ZoneMeshSection.kt`). The model name (header bytes 16..32, our
/// `zone_mesh_name`) starting with '_' selects an alpha-tested cutout at
/// XIM's `discardThreshold` of 0.375; the `0x8000` flag bit marks translucency
/// (water/glass), rendered as `AlphaMode::Blend` — the zone shader emits real
/// alpha for these (see `flags.y` in `zone_ffxi.wesl`). Everything else is
/// opaque. The render mode is NEVER derived from texture alpha content — doing
/// so punches holes in ordinary opaque ground/wall textures that carry
/// incidental transparency.
fn submesh_alpha_mode(zone_mesh_name: &str, blending: u16, has_texture: bool) -> (AlphaMode, f32) {
    if !has_texture {
        (AlphaMode::Opaque, 0.0)
    } else if zone_mesh_name.starts_with('_') {
        (AlphaMode::Mask(0.375), 0.375)
    } else if mmb::MmbRenderState::from_blending(blending).blend_enabled {
        (AlphaMode::Blend, 0.0)
    } else {
        (AlphaMode::Opaque, 0.0)
    }
}

/// Only a blended submesh draws in the sorted transparent phase, so only it takes a band there.
fn submesh_sort_bias(alpha_mode: AlphaMode) -> f32 {
    match alpha_mode {
        AlphaMode::Blend => kuluu_render_core::element_sort::ZONE_TILE_SORT_BIAS,
        _ => 0.0,
    }
}

fn push_system_msg(
    toasts: &mut MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    text: String,
) {
    toasts.write(kuluu_render_core::snapshot::ToastEvent::debug(text));
}

/// Re-sample the already-pooled MMB textures when the Texture Filtering setting
/// changes. Only the sampler varies live; the texel and mip data is baked at
/// load, so we patch the sampler in place rather than rebuild images.
/// The applied-value guard skips the GPU re-upload when an unrelated graphics
/// setting triggered the change. When a pool image's pixel data is already
/// consumed, its asset usage drops to the default first, so the sampler patch
/// re-extracts metadata without asking Bevy to take the data again.
pub fn apply_texture_filtering_system(
    settings: Res<GraphicsSettings>,
    pools: Res<MmbTexPools>,
    mut images: ResMut<Assets<Image>>,
    mut applied: ResMut<AppliedTextureFiltering>,
) {
    let aniso = settings.texture_filtering.anisotropy();
    if applied.anisotropy == Some(aniso) {
        return;
    }
    let mut patch = |handle: &Handle<Image>| {
        if let Some(mut img) = images.get_mut(handle) {
            if img.data.is_none() {
                img.asset_usage = RenderAssetUsages::default();
            }
            img.sampler = bevy::image::ImageSampler::Descriptor(
                crate::zone_texture::zone_sampler_descriptor(aniso),
            );
        }
    };
    for (by_name, first) in pools.by_file.values() {
        for handle in by_name.values() {
            patch(handle);
        }
        if let Some(handle) = first {
            patch(handle);
        }
    }
    applied.anisotropy = Some(aniso);
}

fn mesh_debug_bundle(
    info: kuluu_render_core::components::MmbDebugInfo,
) -> (
    bevy::picking::Pickable,
    kuluu_render_core::components::MmbDebugInfo,
) {
    // IGNORE, not default(): this bundle is attached to every MMB submesh
    // unconditionally, and a blocking Pickable::default() here made MMB props
    // swallow the world-picking ray so entity hitboxes behind them were never
    // hit (kuluu-k929). The off-by-default mesh-debug hover loses MMB hover as a
    // result; it would need its own MeshRayCast to survive opt-in picking.
    (bevy::picking::Pickable::IGNORE, info)
}

#[cfg(test)]
mod tests {
    use super::{
        drop_pooled_textures, mmb_dist_sq_xz, mmb_load_order_key, mmb_load_origins,
        mmb_repass_needed, submesh_alpha_mode, submesh_sort_bias, submesh_texture, LoadMmbRequest,
        LoadedMmb, MmbLoadOrigins, MmbLoadPace, MmbLoadRadii, MmbParseCache, NamedTexture,
        MMB_REEVAL_MOVE_YALMS,
    };
    use crate::zone_texture::ffxi_alpha_remap;
    use bevy::prelude::{default, AlphaMode, Handle, Image, Mat4, Vec3};
    use ffxi_dat::mzb::NO_SUB_AREA_LINK;
    use ffxi_dat::texture::{DecodedTexture, TexFormat};

    const NOWHERE: MmbLoadOrigins = MmbLoadOrigins {
        player: None,
        view: None,
    };

    fn player_at(player: Option<Vec3>) -> MmbLoadOrigins {
        MmbLoadOrigins { player, view: None }
    }

    #[test]
    fn models_load_faster_while_the_overlay_hides_the_world() {
        let (hidden, shown) = (MmbLoadPace::new(true), MmbLoadPace::new(false));
        assert!(hidden.spawn_budget >= 8 * shown.spawn_budget);
        assert!(hidden.max_in_flight > shown.max_in_flight);
    }

    #[test]
    fn repass_triggers_on_events_parses_budget_or_settings() {
        assert!(mmb_repass_needed(
            true, false, false, false, NOWHERE, NOWHERE
        ));
        assert!(mmb_repass_needed(
            false, true, false, false, NOWHERE, NOWHERE
        ));
        assert!(mmb_repass_needed(
            false, false, true, false, NOWHERE, NOWHERE
        ));
        assert!(mmb_repass_needed(
            false, false, false, true, NOWHERE, NOWHERE
        ));
        assert!(!mmb_repass_needed(
            false, false, false, false, NOWHERE, NOWHERE
        ));
    }

    #[test]
    fn a_scene_map_loads_placements_from_the_view_camera() {
        let player_pos = Vec3::new(12.0, 0.0, 540.0);
        let view_pos = Vec3::new(-20.0, 1.0, 285.0);
        let (player, view) = (Some(player_pos), Some(view_pos));
        for cutscene_active in [false, true] {
            assert_eq!(
                mmb_load_origins(true, cutscene_active, player, view),
                MmbLoadOrigins {
                    player: None,
                    view: Some(view_pos),
                }
            );
        }
        assert_eq!(
            mmb_load_origins(true, true, player, None).view,
            Some(player_pos)
        );

        let radii = MmbLoadRadii::new(crate::dat_mzb::DrawDistance::default().world, 1.0);
        let hall = zone_placement_at(Vec3::new(-20.0, 0.0, 300.0));
        let key = |o: MmbLoadOrigins| mmb_load_order_key(&hall, o, radii);
        assert!(
            key(player_at(player)) > 1.0,
            "the player is out of the scene's range"
        );
        assert!(
            key(mmb_load_origins(true, true, player, view)) <= 1.0,
            "the camera is inside it"
        );
        let beside_player = zone_placement_at(Vec3::new(12.0, 0.0, 540.0));
        let near_view = Some(Vec3::new(-20.0, 1.0, -100.0));
        assert!(
            mmb_load_order_key(
                &beside_player,
                mmb_load_origins(true, true, player, near_view),
                radii
            ) > 1.0,
            "a scene map ignores the player"
        );
    }

    /// Metalworks cs 930: the event camera looks at the furnace door while the player stays
    /// at the arrival point, past the door's authored far distance of 60.
    fn furnace_door() -> (LoadMmbRequest, Option<Vec3>, Option<Vec3>) {
        let mut door = lod_flagged_placement_at(Vec3::new(-95.1, 0.0, 0.0));
        door.lod.as_mut().unwrap().thresholds.far_sq = 60.0 * 60.0;
        let player = Some(Vec3::new(-9.168, 0.0, 0.0));
        let view = Some(Vec3::new(-87.0, 1.5, 13.5));
        (door, player, view)
    }

    #[test]
    fn a_cutscene_camera_loads_the_placements_it_looks_at() {
        let (door, player, view) = furnace_door();
        let radii = MmbLoadRadii::new(crate::dat_mzb::DrawDistance::default().world, 1.0);
        let both = mmb_load_origins(false, true, player, view);
        assert!(mmb_load_order_key(&door, player_at(player), radii) > 1.0);
        assert!(mmb_load_order_key(&door, both, radii) <= 1.0);

        let by_player = zone_placement_at(Vec3::new(-9.0, 0.0, 0.0));
        assert!(mmb_load_order_key(&by_player, both, radii) < 0.001);
    }

    #[test]
    fn free_roam_loads_only_from_the_player() {
        let (door, player, view) = furnace_door();
        let radii = MmbLoadRadii::new(crate::dat_mzb::DrawDistance::default().world, 1.0);
        let origins = mmb_load_origins(false, false, player, view);
        assert_eq!(origins, player_at(player));
        assert!(mmb_load_order_key(&door, origins, radii) > 1.0);
        assert_eq!(
            mmb_load_origins(false, false, None, view),
            NOWHERE,
            "free roam never gates loads from the camera"
        );
    }

    #[test]
    fn a_camera_cut_triggers_a_pass_only_during_a_cutscene() {
        let (_, player, view) = furnace_door();
        let cut = Some(Vec3::new(40.0, 1.5, 13.5));
        for (cutscene_active, repass) in [(true, true), (false, false)] {
            let before = mmb_load_origins(false, cutscene_active, player, view);
            let after = mmb_load_origins(false, cutscene_active, player, cut);
            assert_eq!(
                mmb_repass_needed(false, false, false, false, before, after),
                repass,
                "cutscene_active={cutscene_active}"
            );
        }
        assert!(
            mmb_repass_needed(
                false,
                false,
                false,
                false,
                mmb_load_origins(false, false, player, view),
                mmb_load_origins(false, true, player, view),
            ),
            "the start of a cutscene must re-evaluate"
        );
    }

    #[test]
    fn repass_gates_on_reference_position_movement() {
        let prev = Some(Vec3::new(10.0, 0.0, 10.0));
        let near = Some(Vec3::new(10.0 + MMB_REEVAL_MOVE_YALMS * 0.5, 0.0, 10.0));
        let far = Some(Vec3::new(10.0 + MMB_REEVAL_MOVE_YALMS * 2.0, 0.0, 10.0));
        let moved = |last, now| {
            mmb_repass_needed(false, false, false, false, player_at(last), player_at(now))
        };
        assert!(!moved(prev, prev));
        assert!(!moved(prev, near));
        assert!(moved(prev, far));
        assert!(moved(None, prev), "self appearing must re-evaluate");
        assert!(moved(prev, None), "self disappearing must re-evaluate");
    }

    fn zone_placement_at(pos: Vec3) -> LoadMmbRequest {
        LoadMmbRequest {
            area_id: 0,
            light_bindings: Default::default(),
            file_id: 0,
            chunk_idx: 0,
            world_pos: Vec3::ZERO,
            entity_id: None,
            parent: None,
            world_transform: Some(Mat4::from_translation(pos)),
            mirrored_winding: false,
            lod: None,
            door: None,
            slot: crate::dat_mzb::ZONE_SLOT_MAIN,
            sub_area_link: NO_SUB_AREA_LINK,
            voyage_backdrop: false,
        }
    }

    fn entity_spawn_at(pos: Vec3) -> LoadMmbRequest {
        LoadMmbRequest {
            area_id: 0,
            light_bindings: Default::default(),
            file_id: 0,
            chunk_idx: 0,
            world_pos: pos,
            entity_id: Some(7),
            parent: None,
            world_transform: None,
            mirrored_winding: false,
            lod: None,
            door: None,
            slot: crate::dat_mzb::ZONE_SLOT_MAIN,
            sub_area_link: NO_SUB_AREA_LINK,
            voyage_backdrop: false,
        }
    }

    // Selbina at the Minimum preset: farclip 302 scaled by 0.5.
    const RADII: MmbLoadRadii = MmbLoadRadii {
        draw_distance_sq: (151.0 * 1.25) * (151.0 * 1.25),
        draw_scale: 0.5,
    };

    fn lod_flagged_placement_at(pos: Vec3) -> LoadMmbRequest {
        LoadMmbRequest {
            lod: Some(crate::dat_mzb::ZoneMeshLod {
                thresholds: ffxi_dat::mzb::MmbLodThresholds {
                    near_sq: 10.0 * 10.0,
                    mid_sq: 100.0 * 100.0,
                    far_sq: 1000.0 * 1000.0,
                },
                level_mask: 0b111,
                uses_lod_rendering: true,
                placement: [0; 16],
                placement_index: 0,
            }),
            ..zone_placement_at(pos)
        }
    }

    #[test]
    fn lod_flagged_placement_loads_within_its_far_distance() {
        let origin = player_at(Some(Vec3::ZERO));
        // Past the draw-distance radius (188.75) but inside sqrt(0.5) * 1000 * 1.25.
        let far_sea = Vec3::new(500.0, 0.0, 0.0);
        assert!(mmb_load_order_key(&zone_placement_at(far_sea), origin, RADII) > 1.0);
        assert!(mmb_load_order_key(&lod_flagged_placement_at(far_sea), origin, RADII) <= 1.0);
        let beyond = Vec3::new(900.0, 0.0, 0.0);
        assert!(mmb_load_order_key(&lod_flagged_placement_at(beyond), origin, RADII) > 1.0);
    }

    #[test]
    fn unflagged_lod_placement_keeps_the_draw_distance_radius() {
        let origin = player_at(Some(Vec3::ZERO));
        let mut req = lod_flagged_placement_at(Vec3::new(200.0, 0.0, 0.0));
        if let Some(lod) = req.lod.as_mut() {
            lod.uses_lod_rendering = false;
        }
        assert!(mmb_load_order_key(&req, origin, RADII) > 1.0);
    }

    #[test]
    fn dist_key_ignores_vertical_axis() {
        let self_pos = Vec3::new(10.0, 999.0, 20.0);
        let req = zone_placement_at(Vec3::new(13.0, -50.0, 24.0));
        assert_eq!(mmb_dist_sq_xz(&req, self_pos), 3.0 * 3.0 + 4.0 * 4.0);
    }

    #[test]
    fn entity_spawns_sort_ahead_of_any_zone_placement() {
        let origin = player_at(Some(Vec3::ZERO));
        let entity = mmb_load_order_key(
            &entity_spawn_at(Vec3::new(500.0, 0.0, 500.0)),
            origin,
            RADII,
        );
        let nearest_prop =
            mmb_load_order_key(&zone_placement_at(Vec3::new(0.1, 0.0, 0.0)), origin, RADII);
        assert!(entity < nearest_prop);
    }

    #[test]
    fn nearer_zone_placement_sorts_first() {
        let origin = player_at(Some(Vec3::ZERO));
        let near = mmb_load_order_key(&zone_placement_at(Vec3::new(5.0, 0.0, 0.0)), origin, RADII);
        let far = mmb_load_order_key(&zone_placement_at(Vec3::new(50.0, 0.0, 0.0)), origin, RADII);
        assert!(near < far);
    }

    #[test]
    fn underscore_model_is_cutout_at_xim_threshold() {
        // XIM: name.startsWith("_") -> discardThreshold 0.375f.
        let (mode, t) = submesh_alpha_mode("_yashi", 0x0000, true);
        assert_eq!(mode, AlphaMode::Mask(0.375));
        assert_eq!(t, 0.375);
    }

    #[test]
    fn blend_flag_is_translucent_non_underscore_model() {
        // XIM `ZoneMeshSection` 0x8000 -> real alpha blend (water/glass), not a
        // cutout. discard threshold is 0.0 so the shader's mask test never fires.
        let (mode, t) = submesh_alpha_mode("kabuse_m", 0x8000, true);
        assert_eq!(mode, AlphaMode::Blend);
        assert_eq!(t, 0.0);
    }

    #[test]
    fn a_blended_submesh_sorts_in_the_zone_tile_band() {
        use kuluu_render_core::element_sort::ZONE_TILE_SORT_BIAS;
        let (blended, _) = submesh_alpha_mode("kabuse_m", 0x8000, true);
        let (opaque, _) = submesh_alpha_mode("ground01", 0x0000, true);
        assert_eq!(submesh_sort_bias(blended), ZONE_TILE_SORT_BIAS);
        assert_eq!(submesh_sort_bias(opaque), 0.0);
    }

    #[test]
    fn plain_ground_model_stays_opaque() {
        // The regression: a non-underscore model with a non-blend flag (e.g.
        // back-face-cull-disable 0x2000) and incidental texture alpha must NOT
        // be alpha-tested, or the ground gets punched into holes.
        let (mode, t) = submesh_alpha_mode("ground01", 0x2000, true);
        assert_eq!(mode, AlphaMode::Opaque);
        assert_eq!(t, 0.0);
        let (mode, _) = submesh_alpha_mode("ground01", 0x0000, true);
        assert_eq!(mode, AlphaMode::Opaque);
    }

    #[test]
    fn textureless_submesh_is_opaque_even_if_underscore() {
        let (mode, _) = submesh_alpha_mode("_yashi", 0x8000, false);
        assert_eq!(mode, AlphaMode::Opaque);
    }

    /// kuluu-next-39d: an unnamed submesh (the N San d'Oria canal) draws
    /// untextured, as in the reference; a named miss still borrows the first.
    #[test]
    fn unnamed_submesh_takes_no_fallback_texture() {
        let first = Handle::<Image>::default();
        let named = Handle::<Image>::Uuid(bevy::asset::uuid::Uuid::from_u128(7), default());
        let by_name = std::collections::HashMap::from([("san_kab0".to_string(), named.clone())]);
        let some_first = Some(first.clone());
        assert_eq!(submesh_texture("", &by_name, None, &some_first), None);
        assert_eq!(
            submesh_texture("san_kab0", &by_name, None, &some_first),
            Some(named)
        );
        assert_eq!(
            submesh_texture("missing", &by_name, None, &some_first),
            Some(first)
        );
    }

    #[test]
    fn ffxi_alpha_remap_obeys_lotus_spec() {
        assert_eq!(ffxi_alpha_remap(0), 0);
        assert_eq!(ffxi_alpha_remap(15), 0);

        assert_eq!(ffxi_alpha_remap(128), 255);
        assert_eq!(ffxi_alpha_remap(136), 255);
        assert_eq!(ffxi_alpha_remap(255), 255);

        let mut prev = 0u8;
        for raw in 0u16..=255 {
            let cur = ffxi_alpha_remap(raw as u8);
            assert!(
                cur >= prev,
                "remap not monotonic at raw={raw}: prev={prev}, cur={cur}"
            );
            prev = cur;
        }

        for raw in 128u16..=255 {
            assert_eq!(
                ffxi_alpha_remap(raw as u8),
                255,
                "raw {raw} should saturate to 255"
            );
        }
    }

    #[test]
    fn pooled_file_drops_its_decoded_texture_bytes() {
        fn chunk() -> Option<LoadedMmb> {
            Some(LoadedMmb {
                submeshes: Vec::new(),
                textures: vec![NamedTexture {
                    name: "tex".to_string(),
                    texture: DecodedTexture {
                        width: 1,
                        height: 1,
                        format_tag: TexFormat::Bgra32,
                        alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
                        rgba: vec![0xFF; 4],
                    },
                }],
                asset_name: "asset".to_string(),
                zone_mesh_name: "mesh".to_string(),
            })
        }

        let mut cache = MmbParseCache::default();
        cache.by_asset.insert((10, 0), chunk());
        cache.by_asset.insert((10, 1), chunk());
        cache.by_asset.insert((11, 0), chunk());

        drop_pooled_textures(&mut cache, 10);

        for idx in [0usize, 1] {
            let entry = cache.by_asset[&(10, idx)].as_ref().expect("cached chunk");
            assert!(
                entry.textures.is_empty(),
                "a pooled file's chunks must not keep a duplicate of its decoded texels"
            );
        }
        assert_eq!(
            cache.by_asset[&(11, 0)]
                .as_ref()
                .expect("cached chunk")
                .textures
                .len(),
            1,
            "an unpooled file must keep its texels: it has no uploaded handles yet"
        );
    }
}

#[cfg(test)]
mod zone_shadow_cast_tests {
    use super::*;
    use bevy::light::NotShadowCaster;

    fn app_with(zone_shadow_cast: bool) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.insert_resource(GraphicsSettings {
            zone_shadow_cast,
            ..GraphicsSettings::default()
        });
        app.add_plugins(crate::graphics::enhanced::EnhancedZoneShadowCastPlugin);
        let placement = app
            .world_mut()
            .spawn((MmbOverlay, kuluu_render_core::components::CameraOccluder))
            .id();
        let actor_model = app.world_mut().spawn(MmbOverlay).id();
        (app, placement, actor_model)
    }

    #[test]
    fn placements_stay_out_of_the_shadow_pass_by_default() {
        let (mut app, placement, actor_model) = app_with(false);
        app.update();
        assert!(app.world().get::<NotShadowCaster>(placement).is_some());
        assert!(
            app.world().get::<NotShadowCaster>(actor_model).is_none(),
            "only static placements are gated; models on actors keep their own rule"
        );
    }

    #[test]
    fn opting_in_and_out_flips_existing_placements() {
        let (mut app, placement, _) = app_with(false);
        app.update();
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .zone_shadow_cast = true;
        app.update();
        assert!(app.world().get::<NotShadowCaster>(placement).is_none());
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .zone_shadow_cast = false;
        app.update();
        assert!(app.world().get::<NotShadowCaster>(placement).is_some());
    }
}

/// Ru'Aun Gardens and one of its interiors, whose floor pieces name textures only
/// the zone DAT holds.
#[cfg(test)]
mod real_dat_interior_texture_tests {
    use super::{load_file_textures, load_mmb, pool_textures, submesh_texture};
    use crate::zone_texture::TextureQuality;
    use bevy::prelude::{Assets, Image};
    use ffxi_dat::{walk, ChunkKind};

    const RUAUN_ZONE_ID: u16 = 130;
    const RUAUN_INTERIOR: u32 = 524;

    #[test]
    fn an_interior_samples_its_zone_textures_not_its_own_first_one() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let zone_file = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(RUAUN_ZONE_ID).unwrap();
        let interior_file = ffxi_dat::sub_area::sub_area_file_id(RUAUN_INTERIOR);
        let mut images = Assets::<Image>::default();
        let mut pool = |file_id| {
            let textures = load_file_textures(&root, file_id).expect("textures");
            pool_textures(&textures, TextureQuality::default(), &mut images)
        };
        let (zone, _) = pool(zone_file);
        let (own, first) = pool(interior_file);

        let bytes = std::fs::read(root.resolve(interior_file).unwrap().path_under(&root)).unwrap();
        let mut from_zone = 0;
        for (chunk_idx, chunk) in walk(&bytes).filter_map(Result::ok).enumerate() {
            if ChunkKind::from_u8(chunk.kind) != Some(ChunkKind::Mmb) {
                continue;
            }
            for sub in load_mmb(&root, interior_file, chunk_idx)
                .expect("mmb")
                .submeshes
            {
                let name = sub.variant_name.trim();
                if name.is_empty() {
                    continue;
                }
                let sampled = submesh_texture(name, &own, Some(&zone), &first);
                let authored = own.get(name).or_else(|| zone.get(name));
                assert_eq!(sampled.as_ref(), authored, "{name}");
                from_zone += usize::from(!own.contains_key(name));
            }
        }
        assert!(from_zone > 0, "the interior no longer shares zone textures");
    }
}
