#![cfg(not(target_arch = "wasm32"))]

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::tasks::{futures_lite::future, AsyncComputeTaskPool, Task};
use ffxi_dat::{
    scheduler::Scheduler,
    vehicle::{
        hull_mesh_chunks, size4_model, transport_effects_need_routine, PointList, Size4Model,
        Spline, POINT_LIST_KIND,
    },
    walk, ChunkKind, DatRoot,
};
use ffxi_event::vm::scene::EVENT_HEADING_UNITS;
use kuluu_render_actors::cutscene_actor_state::{CutsceneActorState, EventModelPose};
use kuluu_render_actors::routine_timeline::{routine_delta_secs, RoutineClock};
use kuluu_render_effects::scheduler_runtime::{EVENT_ROTATION_TURN_RADIANS, ROUTINE_FPS};
pub use kuluu_render_gfx::zone_spawn_tags::{VoyageBackdrop, VoyageState};
use kuluu_snapshot::{status_type, EntityLook};
use std::collections::HashMap;
use std::sync::Arc;
use {
    kuluu_render_core::{
        components::{PathPosed, WorldEntity},
        entity_table::{EntityRecord, EntityTable},
        vana_time::VanaClock,
    },
    kuluu_render_gfx::{
        action_assets::{ActionAssets, ActorAutoRunEffects, NoModelLoadStarts},
        dat_mmb::LoadMmbRequest,
    },
};

use ffxi_vocab::transport::MODEL_SHIP;

// FFXiMain.dll horizonxi-2023 RVA 0x96E90 / retail-2026-09 RVA 0x97A80 indexes the actor's
// animation number into an .rdata 4CC table (horizonxi-2023 RVA 0x3292B4 / retail-2026-09
// RVA 0x32D42C) whose entries 18..25 read seq0..seq7.
const FIRST_SHIP_ANIMATION: u8 = 18;
const SHIP_ANIMATION_COUNT: u8 = 8;
const PATH_FORWARD: u32 = 8;
const PATH_FACE_DIRECTION: u32 = 2;
/// The age from which a newly seen sequence starts part-way instead of from its first frame.
const SEEK_THRESHOLD_FRAMES: f32 = 600.0;

/// A path stage that starts this few frames after the last one continues it. Ship file 31018
/// leaves two frames between its departure stages.
const PATH_GAP_FRAMES: f32 = 2.0;

/// The meshes, by name, that the reference takes as the hull of a ship. A model with one eases
/// each angle to its new value; any other model of the class turns at once (0x100C4410, 0x100C47F0).
const EASED_HULL_MESHES: [[u8; 4]; 2] = [*b"fune", *b"_fun"];
/// The share of a turn that stays after one routine frame.
const TURN_LEFT_PER_FRAME: f32 = 7.0 / 8.0;

#[derive(Component)]
struct LoadingTransport {
    file_id: u32,
    task: Task<Option<TransportAsset>>,
}
#[derive(Component, Default)]
struct TransportAsset {
    file_id: u32,
    meshes: Vec<usize>,
    routines: Vec<Scheduler>,
    paths: HashMap<[u8; 4], Spline>,
    /// Whether the drawn model turns to a new angle step by step ([`EASED_HULL_MESHES`]).
    eases_turn: bool,
    /// The generators and sounds the ship runs without a routine, such as funnel smoke and
    /// propellers. The loader hands them to the body node.
    effects: Option<Arc<ActionAssets>>,
}

fn load_transport(root: &DatRoot, file_id: u32) -> Option<TransportAsset> {
    let bytes = std::fs::read(root.resolve(file_id).ok()?.path_under(root)).ok()?;
    let mut asset = TransportAsset {
        file_id,
        meshes: hull_mesh_chunks(&bytes),
        routines: Vec::new(),
        paths: HashMap::new(),
        eases_turn: false,
        effects: crate::mog_house::auto_run_effects(&bytes),
    };
    for chunk in walk(&bytes).filter_map(Result::ok) {
        match ChunkKind::from_u8(chunk.kind) {
            Some(ChunkKind::Scheduler) => {
                if let Ok(s) = Scheduler::parse(chunk.name, chunk.data) {
                    asset.routines.push(s);
                }
            }
            Some(ChunkKind::Mmb) => asset.eases_turn |= EASED_HULL_MESHES.contains(&chunk.name),
            _ if chunk.kind == POINT_LIST_KIND => {
                if let Some(p) = PointList::parse(chunk.data).and_then(|p| Spline::new(p.0)) {
                    asset.paths.insert(chunk.name, p);
                }
            }
            _ => {}
        }
    }
    Some(asset)
}

/// The loader that owns the model of a look size 4 entity.
///
/// A loader inserts this when it claims an entity, before its load task
/// finishes. Both loaders skip entities that already carry it, so a later
/// animation change cannot attach a second model. The first route is kept
/// while the entity keeps its model word; whether the reference rebuilds the model after an
/// animation change is not established.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size4ModelOwner {
    Transport,
    Static,
}

/// What a loader built for a look size 4 entity: the model word it was built from and the child
/// node that holds its meshes. Mesh requests name that node, so one still queued when the node
/// goes is dropped.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct Size4ModelBody {
    word: u32,
    pub(crate) root: Entity,
}

/// Spawns the mesh node of a claimed look size 4 entity.
pub(crate) fn spawn_size4_body(
    commands: &mut Commands,
    entity: Entity,
    look: Option<&EntityLook>,
) -> Option<Size4ModelBody> {
    let word = size4_word(look)?;
    let root = commands
        .spawn((Transform::default(), Visibility::default(), ChildOf(entity)))
        .id();
    Some(Size4ModelBody { word, root })
}

/// The mesh request for one chunk of a look size 4 entity's model.
pub(crate) fn size4_mesh_request(
    file_id: u32,
    chunk_idx: usize,
    world_id: u32,
    body: Size4ModelBody,
) -> LoadMmbRequest {
    LoadMmbRequest {
        light_bindings: Default::default(),
        area_id: 0,
        file_id,
        chunk_idx,
        world_pos: Vec3::ZERO,
        entity_id: Some(world_id),
        parent: Some(body.root),
        world_transform: None,
        mirrored_winding: false,
        lod: None,
        door: None,
        slot: 0,
        sub_area_link: 0,
        voyage_backdrop: false,
    }
}

fn size4_word(look: Option<&EntityLook>) -> Option<u32> {
    match look? {
        EntityLook::Transport {
            size: MODEL_SHIP,
            model_id,
            ..
        } => *model_id,
        _ => None,
    }
}

/// Releases the models `owner`'s loader built from a look the entity no longer has: the mesh
/// node goes, and `forget` removes the loader's own state, so the next pass routes the new look.
/// A look the server stops reporting, or a size 4 look without a model word, is not a change.
pub(crate) fn release_stale_size4_bodies(
    commands: &mut Commands,
    entities: &EntityTable,
    claimed: &Query<(Entity, &WorldEntity, &Size4ModelOwner, &Size4ModelBody)>,
    owner: Size4ModelOwner,
    forget: impl Fn(&mut EntityCommands),
) {
    for (entity, world, claimed_by, body) in claimed {
        if *claimed_by != owner {
            continue;
        }
        let Some(look) = entities.get(world.id).and_then(|r| r.entity.look.as_ref()) else {
            continue;
        };
        let stale = match look {
            EntityLook::Transport {
                size: MODEL_SHIP,
                model_id,
                ..
            } => model_id.is_some_and(|now| now != body.word),
            _ => true,
        };
        if stale {
            commands.entity(body.root).try_despawn();
            let mut entity = commands.entity(entity);
            entity.remove::<(Size4ModelOwner, Size4ModelBody)>();
            forget(&mut entity);
        }
    }
}

fn release_stale_transports(
    mut commands: Commands,
    entities: Res<EntityTable>,
    claimed: Query<(Entity, &WorldEntity, &Size4ModelOwner, &Size4ModelBody)>,
) {
    release_stale_size4_bodies(
        &mut commands,
        &entities,
        &claimed,
        Size4ModelOwner::Transport,
        |entity| {
            entity.remove::<(
                LoadingTransport,
                TransportAsset,
                TransportPlayback,
                RenderedTransportPose,
                PathPosed,
            )>();
        },
    );
}

/// The model source for a look size 4 entity, or `None` for any other look.
/// The transport loader and the static look model loader both route through
/// this. [`Size4ModelOwner`] keeps the first route a model word takes.
pub(crate) fn size4_route(look: Option<&EntityLook>, animation: u8) -> Option<Size4Model> {
    match look? {
        EntityLook::Transport {
            size: MODEL_SHIP,
            model_id: Some(word),
            ..
        } => Some(size4_model(*word, animation)),
        _ => None,
    }
}

fn load_transport_models(
    mut commands: Commands,
    entities: Res<EntityTable>,
    candidates: Query<(Entity, &WorldEntity), Without<Size4ModelOwner>>,
    mut loading: Query<(Entity, &WorldEntity, &Size4ModelBody, &mut LoadingTransport)>,
    mut models: MessageWriter<LoadMmbRequest>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    for (entity, world) in &candidates {
        // The reference builds no actor for a hidden spawn, so the route
        // reads the animation the entity carries when it is revealed.
        let Some(record) = entities.get(world.id).filter(|r| r.is_revealed()) else {
            continue;
        };
        let Some(Size4Model::Transport(Some(file_id))) =
            size4_route(record.entity.look.as_ref(), record.entity.animation)
        else {
            continue;
        };
        let Some(body) = spawn_size4_body(&mut commands, entity, record.entity.look.as_ref())
        else {
            continue;
        };
        commands.entity(entity).insert((
            Size4ModelOwner::Transport,
            body,
            // The wire pose stands in until the first path pose, because effects can take their
            // place from the root in the update that ends the load.
            PathPosed,
            native_model_transform(
                wire_native_position(record.entity.pos),
                heading_yaw(record.entity.heading),
            ),
            LoadingTransport {
                file_id,
                task: {
                    let root = root.clone();
                    AsyncComputeTaskPool::get().spawn(async move { load_transport(&root, file_id) })
                },
            },
        ));
    }
    for (entity, world, body, mut pending) in &mut loading {
        let Some(result) = future::block_on(future::poll_once(&mut pending.task)) else {
            continue;
        };
        let mut asset = result.unwrap_or_default();
        {
            for &chunk_idx in &asset.meshes {
                models.write(size4_mesh_request(
                    pending.file_id,
                    chunk_idx,
                    world.id,
                    *body,
                ));
            }
            if let Some(assets) = asset.effects.take() {
                let mut root = commands.entity(body.root);
                root.try_insert(ActorAutoRunEffects { assets });
                if transport_effects_need_routine(pending.file_id) {
                    root.try_insert(NoModelLoadStarts);
                }
            }
            commands.entity(entity).insert((
                asset,
                TransportPlayback::default(),
                RenderedTransportPose::default(),
            ));
        }
        commands.entity(entity).remove::<LoadingTransport>();
    }
}

fn sequence_name(animation: u8) -> Option<[u8; 4]> {
    let sequence = animation
        .checked_sub(FIRST_SHIP_ANIMATION)
        .filter(|s| *s < SHIP_ANIMATION_COUNT)?;
    Some([b's', b'e', b'q', b'0' + sequence])
}

fn sequence_routine(asset: &TransportAsset, animation: u8) -> Option<&Scheduler> {
    let name = sequence_name(animation)?;
    asset.routines.iter().find(|r| r.name == name)
}

/// The pose that a path stage gives a ship.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PathPose {
    position: Vec3,
    /// The turn along the path, or `None` when no stage up to this one turns the ship. It then
    /// keeps the angles it has.
    turn: Option<PathTurn>,
    /// The start frame of the stage that places the ship.
    stage: u32,
    /// Whether that stage still runs. After it the ship stands at its server or event place.
    running: bool,
}

/// How a path stage turns a ship along its path, in radians of the DAT frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PathTurn {
    yaw: f32,
    /// The slope of the path: a ship that climbs or descends lifts or drops its bow
    /// (docs/charts/effects-stages-and-commands-ignored.md, "Slope of a ship on its path").
    pitch: f32,
}

/// The pose that the sequence's path stages give the ship, or `None` when no
/// stage places it. A path stage that was over when this client caught the sequence up places
/// nothing, so a ship that was already docked keeps its wire position and heading
/// (docs/ship-sequence-seek-static-implement-084c-w610-20261226.json).
fn transport_pose(
    asset: &TransportAsset,
    animation: u8,
    elapsed_frames: f32,
    caught_up_frames: f32,
) -> Option<PathPose> {
    let routine = sequence_routine(asset, animation)?;
    let mut placed: Option<PathPose> = None;
    let mut end = 0.0;
    for stage in &routine.stages {
        let Some(motion) = stage.stage.follow_points else {
            continue;
        };
        let Some(path) = asset.paths.get(&stage.stage.id) else {
            continue;
        };
        let continues = stage.frame as f32 - end <= PATH_GAP_FRAMES;
        if stage.frame as f32 > elapsed_frames {
            if let Some(placed) = placed.as_mut() {
                placed.running |= continues;
            }
            break;
        }
        let duration = stage.stage.duration_u32() as f32;
        if caught_up_frames > 0.0 && stage.frame as f32 + duration <= caught_up_frames {
            continue;
        }
        let progress = if duration > 0.0 {
            ((elapsed_frames - stage.frame as f32) / duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let forward = motion.flags & PATH_FORWARD != 0;
        let t = eased_progress(
            if forward { progress } else { 1.0 - progress },
            motion.easing,
        );
        let mut turn = placed.and_then(|last| last.turn).filter(|_| continues);
        if motion.flags & PATH_FACE_DIRECTION != 0 {
            let delta = Vec3::from_array(path.tangent(t));
            let delta = if forward { delta } else { -delta };
            if delta.x != 0.0 || delta.z != 0.0 {
                turn = Some(PathTurn {
                    yaw: -delta.z.atan2(delta.x) + motion.rotation,
                    pitch: delta.y.atan2(delta.x.hypot(delta.z)),
                });
            }
        }
        placed = Some(PathPose {
            position: Vec3::from_array(path.sample(t)),
            turn,
            stage: stage.frame,
            running: progress < 1.0,
        });
        end = stage.frame as f32 + duration;
    }
    placed
}

/// Where a look size 4 model stands without a path: at its server pose, with what a running event
/// wrote over it. The angles are radians about the DAT axes x, y and z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RestPose {
    position: Vec3,
    turn: [f32; 3],
}

impl RestPose {
    pub(crate) fn new(wire: &kuluu_snapshot::Entity, event: Option<EventModelPose>) -> Self {
        let event = event.unwrap_or_default();
        let [x, y, z] = event
            .turn
            .map(|axis| axis.map(|n| n as f32 * EVENT_ROTATION_TURN_RADIANS / EVENT_HEADING_UNITS));
        Self {
            position: event
                .translation
                .map_or_else(|| wire_native_position(wire.pos), native_position),
            turn: [
                x.unwrap_or(0.0),
                y.unwrap_or_else(|| heading_yaw(wire.heading)),
                z.unwrap_or(0.0),
            ],
        }
    }

    /// The reference turns the model about z, then y, then x (0x100C4B50).
    pub(crate) fn transform(self) -> Transform {
        let [x, y, z] = self.turn;
        let placed = native_model_transform(self.position, 0.0);
        placed.with_rotation(placed.rotation * Quat::from_euler(EulerRot::XYZ, x, y, z))
    }
}

/// `drawn` after `frames` routine frames on its way to `target`, the short way round.
fn eased_turn(drawn: [f32; 3], target: [f32; 3], frames: f32) -> [f32; 3] {
    use std::f32::consts::{PI, TAU};
    let share = 1.0 - TURN_LEFT_PER_FRAME.powf(frames);
    std::array::from_fn(|axis| {
        let left = (target[axis] - drawn[axis] + PI).rem_euclid(TAU) - PI;
        drawn[axis] + left * share
    })
}

// FFXiMain.dll horizonxi-2023 RVA 0x5DCC0 / retail-2026-09 RVA 0x5E890: point-list motion
// task ctor. Its easing switch (sin, 1-cos, half-sin, cos-blend) is horizonxi-2023 RVA 0x54F00
// / retail-2026-09 RVA 0x55AD0.
fn eased_progress(t: f32, mode: u32) -> f32 {
    match mode {
        1 => (t * std::f32::consts::FRAC_PI_2).sin(),
        2 => 1.0 - (t * std::f32::consts::FRAC_PI_2).cos(),
        4 => 0.5 - 0.5 * (t * std::f32::consts::PI).cos(),
        _ => t,
    }
}

/// The pose `pose_transports` last wrote for a transport entity: the path sample (or the wire
/// position when no path applies) in the wire frame, and the turn it applied. Read-only
/// observers such as the agent socket `transport_pose` query use it.
#[derive(Component, Default, Debug, Clone, PartialEq)]
pub struct RenderedTransportPose {
    pub name: Option<String>,
    pub pos: kuluu_snapshot::Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Component, Default)]
struct TransportPlayback {
    key: Option<(u8, Option<u32>)>,
    offset_frames: f32,
    /// The age the sequence already had when this client started it part-way, or zero when it
    /// started at its first frame.
    caught_up_frames: f32,
    /// The sequence this client last drew the ship in.
    drawn: Option<(u8, Option<u32>)>,
    /// The sequence whose file routine this model last started. A rebuilt model runs its
    /// auto-run generators anew, so it also starts its sequence anew.
    started: Option<(u8, Option<u32>)>,
    /// The angles that the model was last drawn at.
    turn: Option<[f32; 3]>,
    /// The path stage that turned the ship last frame.
    turning_stage: Option<u32>,
}

impl TransportPlayback {
    /// The angles to draw on the way to `target`. The first angles of a model and of a path stage
    /// apply at once.
    fn step_turn(
        &mut self,
        target: [f32; 3],
        path_stage: Option<u32>,
        frames: Option<f32>,
    ) -> [f32; 3] {
        let starts = path_stage.is_some() && path_stage != self.turning_stage;
        self.turning_stage = path_stage;
        let turn = match (self.turn, frames) {
            (Some(drawn), Some(frames)) if !starts => eased_turn(drawn, target, frames),
            _ => target,
        };
        self.turn = Some(turn);
        turn
    }

    /// Whether the ship draws this frame. A ship that departs while its sequence plays stays
    /// until the sequence ends
    /// (docs/manaclipper-departure-camera-paired-implement-084c-w376-20261225.json).
    /// `age` and `length` are in routine frames.
    fn draws(
        &mut self,
        record: &EntityRecord,
        start: Option<u32>,
        age: Option<f32>,
        length: Option<u32>,
    ) -> bool {
        let key = (record.entity.animation, start);
        let departing = record.entity.status == status_type::DISAPPEAR
            && !record.event_hidden()
            && self.drawn == Some(key)
            && age
                .zip(length)
                .is_some_and(|(age, length)| age < length as f32);
        let draws = departing || !record.is_invisible();
        self.drawn = draws.then_some(key);
        draws
    }

    // FFXiMain.dll horizonxi-2023 RVA 0x96E90 / retail-2026-09 RVA 0x97A80 hands (start, now)
    // frames to the seek routine at horizonxi-2023 RVA 0xC36A0 / retail-2026-09 RVA 0xC4730
    // whose `cmp eax, 0x258` is SEEK_THRESHOLD_FRAMES.
    fn elapsed(&mut self, animation: u8, start: Option<u32>, frames: f32) -> f32 {
        let key = Some((animation, start));
        if self.key != key {
            self.key = key;
            (self.offset_frames, self.caught_up_frames) = if frames < SEEK_THRESHOLD_FRAMES {
                (frames, 0.0)
            } else {
                (0.0, frames)
            };
        }
        (frames - self.offset_frames).max(0.0)
    }
}

/// Poses each ship. A running path stage owns the pose, also during an event: the reference
/// leaves the event and server places unused until the stage ends (0x100A57F0). The server moves
/// its place to the far end of a path before the path ends, so a ship that arrived does not jump
/// (docs/charts/npc-event-opcodes-stepped-over.md, "Where a ship stands after its path").
fn pose_transports(
    table: Res<EntityTable>,
    clock: Res<VanaClock>,
    time: Option<Res<Time>>,
    event: Option<Res<CutsceneActorState>>,
    mut cache: Option<ResMut<kuluu_render_effects::scheduler_runtime::ActionDatCache>>,
    mut query: Query<(
        &WorldEntity,
        &TransportAsset,
        &mut TransportPlayback,
        &mut RenderedTransportPose,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let frames = time.map(|time| time.delta_secs() * ROUTINE_FPS);
    for (world, asset, mut playback, mut rendered, mut transform, mut visibility) in &mut query {
        let Some(record) = table.get(world.id) else {
            continue;
        };
        let wire = &record.entity;
        let shown = |draws| {
            if draws {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            }
        };
        let Some(EntityLook::Transport {
            animation_start, ..
        }) = wire.look
        else {
            *visibility = shown(!record.is_invisible());
            continue;
        };
        let elapsed = animation_start.map(|start| {
            (clock.earth_unix_now()
                - kuluu_render_core::vana_time::EARTH_EPOCH_UNIX as f64
                - start as f64)
                .max(0.0) as f32
                * ROUTINE_FPS
        });
        // The ship's own sequence routine also starts and ends its wake particles; the pose
        // below reads only its path stages. A ship that was docked when the client entered the
        // zone has no wake because the late start ends the wake that its model load began
        // (docs/ship-sequence-seek-static-implement-084c-w610-20261226.json).
        let sequence = Some((wire.animation, animation_start));
        if let Some(cache) = cache.as_mut().filter(|_| playback.started != sequence) {
            playback.started = sequence;
            if let Some(name) = sequence_name(wire.animation) {
                match elapsed.filter(|age| *age >= SEEK_THRESHOLD_FRAMES) {
                    Some(age) => {
                        cache.start_file_routine_late(asset.file_id, world.id, name, age as u32);
                    }
                    None => cache.start_file_routine(asset.file_id, world.id, name),
                }
            }
        }
        let age = elapsed.map(|time| playback.elapsed(wire.animation, animation_start, time));
        let length = sequence_routine(asset, wire.animation).map(Scheduler::end_frame);
        *visibility = shown(playback.draws(record, animation_start, age, length));
        let event = event.as_ref().and_then(|event| event.model_pose(world.id));
        let path = age
            .and_then(|age| transport_pose(asset, wire.animation, age, playback.caught_up_frames))
            .filter(|path| {
                // A departed ship is drawn until its sequence ends, and some servers leave its
                // place at the dock.
                path.running || (event.is_none() && wire.status == status_type::DISAPPEAR)
            });
        let pose = RestPose::new(wire, event);
        let mut pose = path.map_or(pose, |path| RestPose {
            position: path.position,
            turn: match path.turn {
                Some(PathTurn { yaw, pitch }) => [0.0, yaw, pitch],
                None => playback.turn.unwrap_or(pose.turn),
            },
        });
        let path_stage = path.filter(|p| p.turn.is_some()).map(|p| p.stage);
        pose.turn = playback.step_turn(
            pose.turn,
            path_stage,
            frames.filter(|_| asset.eases_turn && !record.actor_released()),
        );
        *transform = pose.transform();
        let RestPose {
            position,
            turn: [_, yaw, pitch],
        } = pose;
        // `wire_native_position` swaps y and z, so the same swap returns the wire frame.
        *rendered = RenderedTransportPose {
            name: wire.name.clone(),
            pos: kuluu_snapshot::Vec3 {
                x: position.x,
                y: position.z,
                z: position.y,
            },
            yaw,
            pitch,
        };
    }
}

/// The wire position in the DAT model space that entity-attached models use.
pub(crate) fn wire_native_position(pos: kuluu_snapshot::Vec3) -> Vec3 {
    Vec3::new(pos.x, pos.z, pos.y)
}

/// [`wire_native_position`] of a place in world space.
fn native_position(world: Vec3) -> Vec3 {
    Vec3::new(world.x, -world.y, -world.z)
}

pub(crate) fn heading_yaw(heading: u8) -> f32 {
    heading as f32 * std::f32::consts::TAU / 256.0
}

/// The entity transform that places a DAT-space model at `position` with `yaw`.
pub(crate) fn native_model_transform(position: Vec3, yaw: f32) -> Transform {
    Transform::from_matrix(kuluu_render_gfx::dat_mzb::placement_bevy_transform(
        Vec3::ONE,
        Vec3::new(0.0, yaw, 0.0),
        position,
    ))
}

pub struct TransportPlugin;
impl Plugin for TransportPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VoyageState>()
            .add_systems(
                Update,
                (release_stale_transports, load_transport_models)
                    .chain()
                    .after(kuluu_render_actors::scene::sync_entities_system),
            )
            .add_systems(
                PostUpdate,
                (pose_transports, pose_voyage).before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// The crossing that the zone login timed. The server clock sets it once, on arrival; the paced
/// update clock then runs it, and only while the scenery is loaded. So it does not follow the
/// server clock, and past its end it starts the route again
/// (docs/voyage-phase-clock-static-implement-084c-w619-20261226.json).
#[derive(Default)]
struct Crossing {
    /// The start, the duration and the clock sync of the login that timed it.
    timed_by: Option<(u32, u16, Option<Instant>)>,
    progress: f64,
}

impl Crossing {
    /// Takes the progress from the server clock when a new login timed the crossing.
    fn seed(&mut self, now: f64, login: Option<Instant>, timing: kuluu_snapshot::Voyage) {
        let timed_by = (timing.start, timing.duration, login);
        if self.timed_by != Some(timed_by) {
            self.timed_by = Some(timed_by);
            self.progress = (now.floor() - f64::from(timing.start)) / f64::from(timing.duration);
            debug!(
                now,
                progress = self.progress,
                "voyage: the login timed the crossing"
            );
        }
    }

    /// The progress to draw now. Then adds one update of `seconds`.
    fn step(&mut self, seconds: f32) -> f32 {
        let drawn = self.progress.clamp(0.0, 1.0) as f32;
        if let Some((_, duration, _)) = self.timed_by {
            self.progress += f64::from(seconds) / f64::from(duration);
            if self.progress > 1.0 {
                self.progress = 0.0;
            }
        }
        drawn
    }
}

/// The progress of a crossing that the login did not time.
fn scheduled_progress(zone: u16, now: f64) -> f32 {
    // vendor/server/src/map/transports/ship_handler.cpp ShipHandler::tick; a server that leaves
    // ShipStart/ShipEnd empty has the crossing timed from the ship's own cycle: the
    // backdrop holds at the berth from the moment boarding closes until the ship is hidden,
    // then runs until riders are put ashore.
    let Some(s) = ffxi_vocab::transport::voyage(zone) else {
        return 0.0;
    };
    let every = f64::from(s.every);
    let into = (now - f64::from(s.offset)).rem_euclid(every);
    let held = (f64::from(s.departs) - f64::from(s.boarding_ends)).rem_euclid(every);
    if (into - f64::from(s.boarding_ends)).rem_euclid(every) < held {
        return 0.0;
    }
    let elapsed = (into - f64::from(s.departs)).rem_euclid(every);
    let duration = (f64::from(s.disembark) - f64::from(s.departs)).rem_euclid(every);
    (elapsed / duration).clamp(0.0, 1.0) as f32
}

fn pose_voyage(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    clock: Res<VanaClock>,
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    mut crossing: Local<Crossing>,
    mut voyage: ResMut<VoyageState>,
    mut query: Query<(&VoyageBackdrop, &mut Transform)>,
) {
    let epoch = kuluu_render_core::vana_time::EARTH_EPOCH_UNIX as f64;
    let timing = scene.snapshot.voyage.filter(|timing| timing.duration != 0);
    match timing {
        Some(timing) => crossing.seed(
            clock.live_earth_unix_now() - epoch,
            clock.synced_at(),
            timing,
        ),
        None => *crossing = Crossing::default(),
    }
    if voyage.file_id != kuluu_render_core::snapshot::effective_zone_file_id(&scene.snapshot) {
        *voyage = VoyageState::default();
        return;
    }
    let (reverse, selector) = timing.map_or((false, 0), |timing| (timing.reverse, timing.route));
    let name = if selector <= 3 {
        [b'c', b'0', b'0', b'0' + selector]
    } else {
        *b"c000"
    };
    let Some((_, route)) = voyage
        .routes
        .iter()
        .find(|(key, _)| *key == name)
        .or_else(|| voyage.routes.iter().find(|(key, _)| *key == *b"c000"))
    else {
        return;
    };
    let progress = if timing.is_some() {
        let drawn = crossing.step(routine_delta_secs(&time, routine_clock.as_deref()));
        trace!(
            now = clock.live_earth_unix_now() - epoch,
            drawn,
            "voyage: drawn progress"
        );
        drawn
    } else {
        scheduled_progress(
            scene.snapshot.zone_id.unwrap_or_default(),
            clock.earth_unix_now() - epoch,
        )
    };
    let t = if reverse { 1.0 - progress } else { progress };
    let position = Vec3::from_array(route.position.sample(t));
    let target = Vec3::from_array(route.facing.sample(t));
    let direction = if reverse {
        position - target
    } else {
        target - position
    };
    let yaw = std::f32::consts::FRAC_PI_2 - direction.z.atan2(direction.x);
    let basis =
        kuluu_render_gfx::dat_mzb::placement_bevy_transform(Vec3::ONE, Vec3::ZERO, Vec3::ZERO);
    let frame = Mat4::from_rotation_y(yaw).inverse() * Mat4::from_translation(-position);
    let world_to_ship = basis * frame * basis;
    voyage.frame = world_to_ship;
    for (backdrop, mut transform) in &mut query {
        *transform = Transform::from_matrix(world_to_ship * backdrop.0);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ffxi_dat::scheduler::{FollowPoints, SchedulerStage, StageKind, TimedStage};
    use kuluu_render_actors::routine_timeline::ActiveScheduler;

    fn stage(frame: u32, id: [u8; 4], flags: u32, easing: u32) -> TimedStage {
        TimedStage {
            frame,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind: StageKind::FollowPoints,
                raw_type: 0x27,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                spell_effect: None,
                light_multiplier: None,
                delay_frames: 0,
                duration_frames: 60,
                id,
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: None,
                follow_points: Some(FollowPoints {
                    flags,
                    easing,
                    rotation: 0.0,
                }),
                screen_color: None,
                afterimage: None,
                random_group: None,
                sound_range: None,
                control_flow: None,
                actor_rotation: None,
                animation_mode: None,
                hand: None,
                turn_toward_step_degrees: None,
                overlay: None,
                local_dir: [0; 4],
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
                routine_call: 0,
            },
        }
    }

    #[test]
    fn size4_route_sends_animation_55_to_the_static_model_path() {
        let ship = |word| EntityLook::Transport {
            size: MODEL_SHIP,
            model_id: Some(word),
            animation_start: None,
            travel_secs: None,
        };
        assert_eq!(
            size4_route(Some(&ship(0x13B)), 55),
            Some(Size4Model::Static(Some(0xC92A)))
        );
        assert_eq!(
            size4_route(Some(&ship(0x13B)), FIRST_SHIP_ANIMATION),
            Some(Size4Model::Transport(Some(0x791C + 0x13B)))
        );
        assert_eq!(
            size4_route(Some(&ship(0x13B)), 0),
            Some(Size4Model::Transport(Some(0x791C + 0x13B)))
        );
        let lift = EntityLook::Transport {
            size: ffxi_vocab::transport::MODEL_ELEVATOR,
            model_id: Some(0x13B),
            animation_start: None,
            travel_secs: None,
        };
        assert_eq!(size4_route(Some(&lift), 55), None);
        let unknown_word = EntityLook::Transport {
            size: MODEL_SHIP,
            model_id: None,
            animation_start: None,
            travel_secs: None,
        };
        assert_eq!(size4_route(Some(&unknown_word), 55), None);
        assert_eq!(size4_route(None, 55), None);
    }

    /// A DAT root with one empty file entry. No model file resolves, so each
    /// loader claims and finishes without reading model data.
    pub(crate) struct EmptyRoot(std::path::PathBuf);

    impl EmptyRoot {
        pub(crate) fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "kuluu-size4-{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
            std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
            Self(path)
        }

        fn shared(&self) -> kuluu_render_core::dat_root::SharedDatRoot {
            kuluu_render_core::dat_root::SharedDatRoot(Some(std::sync::Arc::new(
                DatRoot::open(&self.0).unwrap().with_overlays(Vec::new()),
            )))
        }
    }

    impl Drop for EmptyRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) const SIZE4_ID: u32 = 0x0100_0001;

    pub(crate) fn size4_entity(animation: u8, status: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: SIZE4_ID,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(EntityLook::Transport {
                size: MODEL_SHIP,
                model_id: Some(0x13B),
                animation_start: None,
                travel_secs: None,
            }),
            animation,
            animationsub: 0,
            mount: None,
            status,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    /// An app with the transport loader and, optionally, the static look
    /// model loader, holding one look size 4 entity.
    pub(crate) fn size4_app(
        root: &EmptyRoot,
        with_static: bool,
        animation: u8,
        status: u8,
    ) -> (App, Entity) {
        AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<LoadMmbRequest>()
            .insert_resource(root.shared())
            .insert_resource(VanaClock::anchored_at_hour(6.0))
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<EntityTable>()
            .add_plugins(TransportPlugin);
        if with_static {
            app.add_plugins(crate::static_look_model::StaticLookModelPlugin);
        }
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&size4_entity(animation, status));
        let entity = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: SIZE4_ID,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        (app, entity)
    }

    fn set_animation(app: &mut App, animation: u8) {
        set_state(app, animation, 0);
    }

    fn set_state(app: &mut App, animation: u8, status: u8) {
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&size4_entity(animation, status));
    }

    /// Updates until `done` holds, so the async load task can finish.
    pub(crate) fn update_until(app: &mut App, done: impl Fn(&World) -> bool) {
        for _ in 0..1000 {
            app.update();
            if done(app.world()) {
                return;
            }
            std::thread::yield_now();
        }
        panic!("the load did not finish");
    }

    fn has_transport_model(world: &World, entity: Entity) -> bool {
        world.get::<LoadingTransport>(entity).is_some()
            || world.get::<TransportAsset>(entity).is_some()
    }

    fn has_static_model(world: &World, entity: Entity) -> bool {
        use crate::static_look_model::{LoadingStaticLookModel, StaticLookModel};
        world.get::<LoadingStaticLookModel>(entity).is_some()
            || world.get::<StaticLookModel>(entity).is_some()
    }

    #[test]
    fn a_built_static_model_keeps_its_owner_after_the_animation_leaves_55() {
        let root = EmptyRoot::new("static");
        let (mut app, entity) = size4_app(&root, true, 55, 0);
        update_until(&mut app, |world| {
            world
                .get::<crate::static_look_model::StaticLookModel>(entity)
                .is_some()
        });
        assert!(!has_transport_model(app.world(), entity));
        set_animation(&mut app, 0);
        for _ in 0..5 {
            app.update();
        }
        assert!(!has_transport_model(app.world(), entity));
        assert!(has_static_model(app.world(), entity));
        assert_eq!(
            app.world().get::<Size4ModelOwner>(entity),
            Some(&Size4ModelOwner::Static)
        );
    }

    #[test]
    fn a_built_transport_keeps_its_owner_after_the_animation_becomes_55() {
        let root = EmptyRoot::new("transport");
        let (mut app, entity) = size4_app(&root, true, 0, 0);
        app.update();
        assert!(app.world().get::<PathPosed>(entity).is_some());
        assert_eq!(
            app.world().get::<Transform>(entity),
            Some(&native_model_transform(Vec3::ZERO, 0.0)),
            "the wire pose stands in from the start of the load"
        );
        update_until(&mut app, |world| {
            world.get::<TransportAsset>(entity).is_some()
        });
        assert!(!has_static_model(app.world(), entity));
        assert!(app.world().get::<PathPosed>(entity).is_some());
        set_animation(&mut app, 55);
        for _ in 0..5 {
            app.update();
        }
        assert!(!has_static_model(app.world(), entity));
        assert!(has_transport_model(app.world(), entity));
        assert_eq!(
            app.world().get::<Size4ModelOwner>(entity),
            Some(&Size4ModelOwner::Transport)
        );
    }

    #[test]
    fn without_the_static_plugin_transports_load_and_animation_55_is_ignored() {
        let root = EmptyRoot::new("omitted");
        let (mut app, furniture) = size4_app(&root, false, 55, 0);
        for _ in 0..5 {
            app.update();
        }
        assert!(!has_transport_model(app.world(), furniture));
        assert!(app.world().get::<Size4ModelOwner>(furniture).is_none());

        let (mut app, ship) = size4_app(&root, false, FIRST_SHIP_ANIMATION, 0);
        update_until(&mut app, |world| {
            world.get::<TransportAsset>(ship).is_some()
        });
        assert_eq!(
            app.world().get::<Size4ModelOwner>(ship),
            Some(&Size4ModelOwner::Transport)
        );
    }

    #[test]
    fn a_hidden_size4_entity_has_no_model_owner() {
        let root = EmptyRoot::new("hidden");
        for with_static in [true, false] {
            for animation in [0, 55] {
                let (mut app, entity) =
                    size4_app(&root, with_static, animation, status_type::CUTSCENE_ONLY);
                for _ in 0..5 {
                    app.update();
                }
                assert!(app.world().get::<Size4ModelOwner>(entity).is_none());
                assert!(!has_transport_model(app.world(), entity));
                assert!(!has_static_model(app.world(), entity));
            }
        }
    }

    #[test]
    fn a_hidden_spawn_routes_by_its_animation_at_reveal() {
        let root = EmptyRoot::new("reveal");
        for (spawned, revealed, owner) in [
            (0, 55, Size4ModelOwner::Static),
            (55, 0, Size4ModelOwner::Transport),
        ] {
            let (mut app, entity) = size4_app(&root, true, spawned, status_type::CUTSCENE_ONLY);
            for _ in 0..5 {
                app.update();
            }
            set_state(&mut app, revealed, 0);
            update_until(&mut app, |world| {
                world.get::<TransportAsset>(entity).is_some()
                    || world
                        .get::<crate::static_look_model::StaticLookModel>(entity)
                        .is_some()
            });
            assert_eq!(app.world().get::<Size4ModelOwner>(entity), Some(&owner));
        }
    }

    fn set_look(app: &mut App, animation: u8, look: EntityLook) {
        let mut entity = size4_entity(animation, 0);
        entity.look = Some(look);
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&entity);
    }

    fn ship_look(word: Option<u32>) -> EntityLook {
        EntityLook::Transport {
            size: MODEL_SHIP,
            model_id: word,
            animation_start: None,
            travel_secs: None,
        }
    }

    fn body_root(world: &World, entity: Entity) -> Option<Entity> {
        world.get::<Size4ModelBody>(entity).map(|body| body.root)
    }

    #[test]
    fn a_new_model_word_replaces_the_built_model() {
        let root = EmptyRoot::new("word");
        for animation in [0, 55] {
            let (mut app, entity) = size4_app(&root, true, animation, 0);
            update_until(&mut app, |world| {
                has_transport_model(world, entity) || has_static_model(world, entity)
            });
            let first = body_root(app.world(), entity).unwrap();
            assert_eq!(app.world().get::<ChildOf>(first).unwrap().parent(), entity);

            set_look(&mut app, animation, ship_look(None));
            app.update();
            assert_eq!(body_root(app.world(), entity), Some(first), "no word");

            set_look(&mut app, animation, ship_look(Some(0x17B)));
            update_until(&mut app, |world| {
                body_root(world, entity).is_some_and(|body| body != first)
            });
            assert!(app.world().get_entity(first).is_err(), "{animation}");
        }
    }

    #[test]
    fn a_look_that_is_not_size_4_leaves_no_model_behind() {
        let root = EmptyRoot::new("relook");
        for animation in [0, 55] {
            let (mut app, entity) = size4_app(&root, true, animation, 0);
            update_until(&mut app, |world| {
                has_transport_model(world, entity) || has_static_model(world, entity)
            });
            let body = body_root(app.world(), entity).unwrap();
            set_look(&mut app, animation, EntityLook::Standard { modelid: 1 });
            for _ in 0..5 {
                app.update();
            }
            assert!(app.world().get_entity(body).is_err(), "{animation}");
            assert!(app.world().get::<PathPosed>(entity).is_none());
            assert!(app.world().get::<Size4ModelOwner>(entity).is_none());
            assert!(!has_transport_model(app.world(), entity));
            assert!(!has_static_model(app.world(), entity));
        }
    }

    /// Zone changes and despawns both remove the wire entity.
    #[test]
    fn a_despawned_entity_takes_its_model_with_it() {
        let root = EmptyRoot::new("despawn");
        for animation in [0, 55] {
            let (mut app, entity) = size4_app(&root, true, animation, 0);
            update_until(&mut app, |world| {
                has_transport_model(world, entity) || has_static_model(world, entity)
            });
            let body = body_root(app.world(), entity).unwrap();
            app.world_mut().despawn(entity);
            app.update();
            assert!(app.world().get_entity(body).is_err(), "{animation}");
        }
    }

    #[test]
    fn a_size4_mesh_request_names_the_body_node() {
        let mut world = World::new();
        let body = Size4ModelBody {
            word: 0x13B,
            root: world.spawn_empty().id(),
        };
        let request = size4_mesh_request(0xC92A, 3, SIZE4_ID, body);
        assert_eq!(request.parent, Some(body.root));
        assert_eq!(request.entity_id, Some(SIZE4_ID));
    }

    const BARGE_WORD: u32 = 16;
    const BARGE_FILE_ID: u32 = 31020;

    #[test]
    fn the_carpenters_landing_barge_routes_to_its_own_ship_file() {
        for animation in FIRST_SHIP_ANIMATION..FIRST_SHIP_ANIMATION + SHIP_ANIMATION_COUNT {
            assert_eq!(
                size4_route(Some(&ship_look(Some(BARGE_WORD))), animation),
                Some(Size4Model::Transport(Some(BARGE_FILE_ID))),
                "{animation}"
            );
        }
    }

    #[test]
    fn real_dat_barge_carries_a_hull_and_self_running_smoke() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let asset = load_transport(&root, BARGE_FILE_ID).unwrap();
        assert!(!asset.meshes.is_empty());
        assert!(asset.effects.unwrap().particle_defs[b"smk1"].auto_run);
    }

    const FERRY_FILE_ID: u32 = 31008;
    const AIRSHIP_FILE_ID: u32 = 31004;

    fn ship_routines(
        root: &DatRoot,
        file_id: u32,
    ) -> (
        Vec<Scheduler>,
        kuluu_render_gfx::action_assets::ActionAssets,
    ) {
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(root)).unwrap();
        let (routines, assets, _) = kuluu_render_gfx::action_assets::parse_action_bytes(&bytes);
        (routines, assets)
    }

    /// The generators that stages of `kind` name, sorted.
    fn named_by(routine: &ActiveScheduler, kind: StageKind) -> Vec<[u8; 4]> {
        let mut names: Vec<[u8; 4]> = routine
            .stages
            .iter()
            .filter(|t| t.stage.kind == kind)
            .map(|t| t.stage.id)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// docs/ship-sequence-seek-static-implement-084c-w610-20261226.json: the arrival names
    /// each wake generator of the ferry, so a client that enters with the ferry docked ends all
    /// four and starts none.
    #[test]
    fn real_dat_ferry_docked_at_zone_entry_ends_its_wake() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let (routines, assets) = ship_routines(&root, FERRY_FILE_ID);
        let mut wake: Vec<[u8; 4]> = assets
            .particle_defs
            .iter()
            .filter(|(_, def)| def.auto_run)
            .map(|(name, _)| *name)
            .collect();
        wake.sort_unstable();
        assert_eq!(wake, [*b"g001", *b"g002", *b"g003", *b"g03a"]);

        let arrival = ActiveScheduler::from_main(&routines, b"seq0").unwrap();
        assert_eq!(named_by(&arrival, StageKind::Particle)[1..5], wake[..]);
        let docked_frames = arrival.end_frame() + 1000;
        let docked = arrival.started_at_frame(docked_frames, &assets);
        assert_eq!(named_by(&docked, StageKind::StopParticle), wake);
        assert!(named_by(&docked, StageKind::Particle).is_empty());

        // Still under way: the first wake has expired, and the docking wake is yet to start. The
        // engine sound of frame 0 lives longer and plays on.
        let approaching = ActiveScheduler::from_main(&routines, b"seq0")
            .unwrap()
            .started_at_frame(SEEK_THRESHOLD_FRAMES as u32, &assets);
        assert!(named_by(&approaching, StageKind::Particle).contains(b"g001"));
        assert!(approaching
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle && wake.contains(&t.stage.id))
            .all(|t| t.frame >= SEEK_THRESHOLD_FRAMES as u32));
    }

    /// The door lamp stars have no starter: the model load skips them and no routine names them
    /// (docs/charts/world-render-airship-deck-lamps.md). `main` names every other auto-run one.
    #[test]
    fn real_dat_airship_routines_start_every_auto_run_generator_but_the_lamp_stars() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let (routines, assets) = ship_routines(&root, AIRSHIP_FILE_ID);
        let named: std::collections::BTreeSet<[u8; 4]> = routines
            .iter()
            .flat_map(|routine| &routine.stages)
            .map(|timed| timed.stage.id)
            .collect();
        let mut unnamed: Vec<[u8; 4]> = assets
            .particle_defs
            .iter()
            .filter(|(name, def)| def.auto_run && !named.contains(*name))
            .map(|(name, _)| *name)
            .collect();
        unnamed.sort_unstable();
        assert_eq!(unnamed, [*b"spl1", *b"spl2"]);
    }

    /// No sequence of the barge names its smoke, so no late start ends it.
    #[test]
    fn real_dat_barge_sequences_leave_its_smoke_running() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let (routines, assets) = ship_routines(&root, BARGE_FILE_ID);
        assert!(assets.particle_defs[b"smk1"].auto_run);
        let mut sequences = 0;
        for animation in FIRST_SHIP_ANIMATION..FIRST_SHIP_ANIMATION + SHIP_ANIMATION_COUNT {
            let name = sequence_name(animation).unwrap();
            let Some(routine) = ActiveScheduler::from_main(&routines, &name) else {
                continue;
            };
            sequences += 1;
            let frames = routine.end_frame() + 1000;
            let late = routine.started_at_frame(frames, &assets);
            assert!(late.stages.iter().all(|t| t.stage.id != *b"smk1"));
        }
        assert!(sequences > 0);
    }

    #[test]
    fn a_loaded_ship_hands_its_effects_to_its_body_node() {
        for (file_id, routine_only) in [(BARGE_FILE_ID, false), (AIRSHIP_FILE_ID, true)] {
            loaded_ship_hands_over_its_effects(file_id, routine_only);
        }
    }

    fn loaded_ship_hands_over_its_effects(file_id: u32, routine_only: bool) {
        let root = EmptyRoot::new("effects");
        let (mut app, ship) = size4_app(&root, false, FIRST_SHIP_ANIMATION, 0);
        update_until(&mut app, |world| {
            world.get::<Size4ModelBody>(ship).is_some()
        });
        app.world_mut().entity_mut(ship).insert(LoadingTransport {
            file_id,
            task: AsyncComputeTaskPool::get().spawn(async {
                Some(TransportAsset {
                    effects: Some(Arc::new(ActionAssets::default())),
                    ..Default::default()
                })
            }),
        });
        let body = body_root(app.world(), ship).unwrap();
        update_until(&mut app, |world| {
            world.get::<ActorAutoRunEffects>(body).is_some()
        });
        assert!(app.world().get::<ActorAutoRunEffects>(ship).is_none());
        assert_eq!(
            app.world().get::<NoModelLoadStarts>(body).is_some(),
            routine_only,
            "file {file_id}"
        );
    }

    #[test]
    fn without_the_static_plugin_a_revealed_ship_loads() {
        let root = EmptyRoot::new("omitted-reveal");
        let (mut app, ship) = size4_app(
            &root,
            false,
            FIRST_SHIP_ANIMATION,
            status_type::CUTSCENE_ONLY,
        );
        for _ in 0..5 {
            app.update();
        }
        assert!(app.world().get::<Size4ModelOwner>(ship).is_none());
        set_state(&mut app, FIRST_SHIP_ANIMATION, 0);
        update_until(&mut app, |world| {
            world.get::<TransportAsset>(ship).is_some()
        });
    }

    /// The path runs along +x and climbs, which is -y in the DAT, at 3 in 4.
    #[test]
    fn a_ship_lifts_its_bow_by_the_slope_of_its_path() {
        const FACING: u32 = PATH_FACE_DIRECTION;
        let slope = 0.75_f32.atan();
        for (flags, bow_height) in [(PATH_FORWARD | FACING, 0.6), (FACING, -0.6)] {
            let asset = TransportAsset {
                routines: vec![Scheduler {
                    name: *b"seq0",
                    stages: vec![stage(0, *b"path", flags, 0)],
                }],
                paths: HashMap::from([(
                    *b"path",
                    Spline::new(vec![[0.0, 0.0, 0.0], [40.0, -30.0, 0.0]]).unwrap(),
                )]),
                ..Default::default()
            };
            let pose = transport_pose(&asset, FIRST_SHIP_ANIMATION, 30.0, 0.0).unwrap();
            let turn = pose.turn.unwrap();
            assert!((turn.pitch.abs() - slope).abs() < 0.001, "{turn:?}");
            let ship = RestPose {
                position: pose.position,
                turn: [0.0, turn.yaw, turn.pitch],
            }
            .transform();
            let bow = ship.rotation * Vec3::X;
            assert!((bow.y - bow_height).abs() < 0.001, "{flags}: {bow}");
            let along = if flags & PATH_FORWARD != 0 { 0.8 } else { -0.8 };
            assert!((bow.x - along).abs() < 0.001, "{flags}: {bow}");
        }
    }

    #[test]
    fn transport_state_contract() {
        let asset = TransportAsset {
            routines: vec![Scheduler {
                name: *b"seq0",
                stages: vec![stage(0, *b"path", 3, 2), stage(60, *b"dock", 9, 0)],
            }],
            paths: HashMap::from([
                (
                    *b"path",
                    Spline::new(vec![[10.0, 0.0, 0.0], [110.0, 0.0, 0.0]]).unwrap(),
                ),
                (
                    *b"dock",
                    Spline::new(vec![[10.0, 0.0, 0.0], [10.0, 0.0, 30.0]]).unwrap(),
                ),
            ]),
            ..Default::default()
        };
        let start = transport_pose(&asset, FIRST_SHIP_ANIMATION, 0.0, 0.0).unwrap();
        assert!(start.position.distance(Vec3::new(110.0, 0.0, 0.0)) < 0.001);
        let mid = transport_pose(&asset, FIRST_SHIP_ANIMATION, 30.0, 0.0).unwrap();
        assert!(mid.position.distance(Vec3::new(39.289_32, 0.0, 0.0)) < 0.001);
        assert!((mid.turn.unwrap().yaw.abs() - std::f32::consts::PI).abs() < 0.001);
        let dock = transport_pose(&asset, FIRST_SHIP_ANIMATION, 90.0, 0.0).unwrap();
        assert!(dock.position.distance(Vec3::new(10.0, 0.0, 15.0)) < 0.001);
        let late = transport_pose(&asset, FIRST_SHIP_ANIMATION, 9000.0, 0.0).unwrap();
        assert!(late.position.distance(Vec3::new(10.0, 0.0, 30.0)) < 0.001);
        assert!(transport_pose(&asset, 0, 0.0, 0.0).is_none());

        assert!((eased_progress(0.5, 1) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.0001);
        let mut playback = TransportPlayback::default();
        assert_eq!(playback.elapsed(18, Some(100), 300.0), 0.0);
        assert_eq!(playback.elapsed(18, Some(100), 360.0), 60.0);
        assert_eq!(playback.elapsed(19, Some(200), 900.0), 900.0);
        assert_eq!(playback.elapsed(18, Some(300), 600.0), 600.0);
        assert_eq!(playback.caught_up_frames, 600.0);
        // Both path stages are over at a catch-up of 600 frames, so neither places the ship.
        assert!(transport_pose(&asset, FIRST_SHIP_ANIMATION, 600.0, 600.0).is_none());
        // A catch-up in the middle of the first stage still follows it.
        assert!(transport_pose(&asset, FIRST_SHIP_ANIMATION, 30.0, 30.0).is_some());
        assert_eq!(playback.elapsed(19, Some(400), 599.0), 0.0);
        assert_eq!(playback.caught_up_frames, 0.0);
        voyage_frame_contract();

        // vendor/server/data/zones/mhaura/zone.yaml mhaura_selbina_boat: every 1152,
        // offset 920, docked ends at 233, departing hides the ship at 272, riders
        // ashore at 26.
        let s = ffxi_vocab::transport::voyage(228).unwrap();
        assert_eq!(
            (s.every, s.offset, s.boarding_ends, s.departs, s.disembark),
            (1152, 920, 233, 272, 26)
        );
        let cycle = |into: f64| f64::from(s.offset) + into;
        assert_eq!(scheduled_progress(228, cycle(233.0)), 0.0);
        assert_eq!(scheduled_progress(228, cycle(271.0)), 0.0);
        assert_eq!(scheduled_progress(228, cycle(272.0)), 0.0);
        assert_eq!(scheduled_progress(228, cycle(1152.0 + 26.0)), 1.0);
        let halfway = scheduled_progress(228, cycle(272.0 + 453.0));
        assert!((halfway - 0.5).abs() < 0.0001);
        assert!((scheduled_progress(228, cycle(1152.0 + 272.0 + 453.0)) - halfway).abs() < 0.0001);
    }

    #[test]
    fn a_timed_crossing_takes_the_server_clock_once_then_runs_on_paced_updates() {
        let timing = kuluu_snapshot::Voyage {
            start: 1000,
            duration: 900,
            reverse: false,
            route: 1,
        };
        let mut crossing = Crossing::default();
        crossing.seed(1450.9, None, timing);
        assert_eq!(crossing.step(0.0), 0.5, "whole seconds of the server clock");
        crossing.seed(1540.0, None, timing);
        assert_eq!(crossing.step(9.0), 0.5, "the draw comes before the update");
        assert!((crossing.step(0.0) - 0.51).abs() < 1e-6);

        let next = kuluu_snapshot::Voyage {
            start: 2000,
            ..timing
        };
        crossing.seed(1910.0, None, next);
        assert_eq!(crossing.step(180.0), 0.0, "before the start");
        assert!((crossing.step(0.0) - 0.1).abs() < 1e-6);

        crossing.step(801.0);
        assert!((crossing.step(18.0) - 0.99).abs() < 1e-6);
        assert_eq!(
            crossing.step(0.0),
            0.0,
            "past the end the route starts again"
        );

        crossing.seed(2450.0, Some(Instant::now()), next);
        assert_eq!(crossing.step(0.0), 0.5, "a new login times it again");
    }

    #[test]
    fn a_paced_crossing_falls_behind_the_server_clock_at_the_original_rate() {
        const RIDE_SECS: f32 = 200.0;
        const HOST_FPS: f32 = 30.0;
        let timing = kuluu_snapshot::Voyage {
            start: 1000,
            duration: 900,
            reverse: false,
            route: 1,
        };
        let mut crossing = Crossing::default();
        let mut clock = RoutineClock::paced();
        crossing.seed(1000.0, None, timing);
        for _ in 0..(RIDE_SECS * HOST_FPS) as u32 {
            clock.advance(1.0 / HOST_FPS);
            crossing.step(clock.delta_secs());
        }
        // Two sixtieths for each 34 ms of host time.
        let expected = RIDE_SECS * (2.0 / 60.0) / 0.034;
        assert!((crossing.step(0.0) * 900.0 - expected).abs() < 0.1);
    }

    #[test]
    fn a_crossing_waits_for_its_scenery() {
        use kuluu_render_core::snapshot::SceneState;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(100),
            ))
            .insert_resource(VanaClock::anchored_at_hour(6.0))
            .insert_resource(SceneState {
                snapshot: kuluu_snapshot::SceneSnapshot {
                    zone_id: Some(228),
                    voyage: Some(kuluu_snapshot::Voyage {
                        start: 864,
                        duration: 10,
                        reverse: false,
                        route: 0,
                    }),
                    ..Default::default()
                },
                ..Default::default()
            })
            .init_resource::<VoyageState>()
            .add_systems(Update, pose_voyage);
        for _ in 0..10 {
            app.update();
        }
        app.insert_resource(VoyageState::new(
            328,
            vec![(
                *b"c000",
                ffxi_dat::vehicle::VoyageRoute {
                    position: Spline::new(vec![[100.0, 0.0, 200.0], [110.0, 0.0, 210.0]]).unwrap(),
                    facing: Spline::new(vec![[100.0, 0.0, 210.0], [110.0, 0.0, 220.0]]).unwrap(),
                },
            )],
        ));
        let from_start = |app: &App| {
            let frame = app.world().resource::<VoyageState>().frame;
            frame
                .transform_point3(Vec3::new(100.0, 0.0, -200.0))
                .length()
        };
        app.update();
        assert!(from_start(&app) < 0.001, "no update ran while it loaded");
        app.update();
        assert!(from_start(&app) > 0.05);
    }

    fn voyage_frame_contract() {
        use kuluu_render_core::snapshot::SceneState;
        let mut app = App::new();
        let clock = VanaClock::anchored_at_hour(6.0);
        app.add_plugins(MinimalPlugins)
            .insert_resource(clock)
            .insert_resource(SceneState {
                snapshot: kuluu_snapshot::SceneSnapshot {
                    zone_id: Some(228),
                    voyage: Some(kuluu_snapshot::Voyage {
                        start: 2000,
                        duration: 900,
                        reverse: false,
                        route: 0,
                    }),
                    ..Default::default()
                },
                ..Default::default()
            })
            .insert_resource(VoyageState::new(
                328,
                vec![(
                    *b"c000",
                    ffxi_dat::vehicle::VoyageRoute {
                        position: Spline::new(vec![[100.0, 0.0, 200.0], [110.0, 0.0, 210.0]])
                            .unwrap(),
                        facing: Spline::new(vec![[100.0, 0.0, 210.0], [110.0, 0.0, 220.0]])
                            .unwrap(),
                    },
                )],
            ))
            .add_systems(Update, pose_voyage);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .voyage
            .as_mut()
            .unwrap()
            .route = 2;
        {
            let mut voyage = app.world_mut().resource_mut::<VoyageState>();
            let mut decoy = voyage.routes[0].clone();
            decoy.0 = *b"c003";
            decoy.1.position =
                Spline::new(vec![[999.0, 0.0, 999.0], [1000.0, 0.0, 1000.0]]).unwrap();
            voyage.routes.insert(0, decoy);
        }
        let backdrop = app
            .world_mut()
            .spawn((
                VoyageBackdrop(Mat4::from_translation(Vec3::new(100.0, 0.0, -200.0))),
                Transform::IDENTITY,
            ))
            .id();
        let passenger = app
            .world_mut()
            .spawn(Transform::from_xyz(0.15, 2.1, -3.25))
            .id();
        app.update();
        assert!(
            app.world()
                .get::<Transform>(backdrop)
                .unwrap()
                .translation
                .length()
                < 0.001
        );
        assert_eq!(
            app.world().get::<Transform>(passenger).unwrap().translation,
            Vec3::new(0.15, 2.1, -3.25)
        );
        assert!(
            app.world()
                .resource::<VoyageState>()
                .frame
                .transform_point3(Vec3::new(100.0, 0.0, -200.0))
                .length()
                < 0.001,
            "the voyage frame is the scenery's matrix"
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .voyage
            .as_mut()
            .unwrap()
            .route = u8::MAX;
        app.update();
        assert!(
            app.world()
                .get::<Transform>(backdrop)
                .unwrap()
                .translation
                .length()
                < 0.001,
            "route transform must not accumulate"
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(248);
        app.update();
        let left = app.world().resource::<VoyageState>();
        assert!(left.routes.is_empty());
        assert_eq!(left.frame, Mat4::IDENTITY);
    }

    #[test]
    fn installed_ferry_has_a_walkable_ship_and_separate_backdrop() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        const FERRY_ZONE_FILE: u32 = 328;
        let (submeshes, instances) =
            kuluu_render_gfx::dat_mzb::load_mzb_placed(&root, FERRY_ZONE_FILE, None).unwrap();
        let geometry = kuluu_render_gfx::dat_mzb::build_collision_geometry(
            &submeshes,
            &instances,
            Some(FERRY_ZONE_FILE),
        );
        let mut collision = kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::default();
        collision.set_block(0, geometry);
        let floor = collision
            .ground_nearest(Vec2::new(0.15, -3.25), 2.1)
            .expect("ship deck at LSB zone-in position");
        assert!((floor - 2.1).abs() < 0.1, "floor={floor}");
        let build =
            kuluu_render_gfx::dat_mzb::build_zone_mmb_spawns(&root, FERRY_ZONE_FILE, None, None)
                .unwrap();
        assert!(!build.voyage_routes.is_empty());
        assert!(build.spawns.iter().any(|s| s.voyage_backdrop));
        assert!(build
            .spawns
            .iter()
            .any(|s| !s.voyage_backdrop && s.door.is_some()));
        assert!(build
            .spawns
            .iter()
            .filter(|s| !s.voyage_backdrop)
            .all(|s| s.chunk_idx > 220));
    }

    /// The length of the Manaclipper departure sequence, in routine frames.
    const DEPARTURE_FRAMES: f32 = 2700.0;
    /// How long ago the test sequence started: past the seek threshold, so the playback offset
    /// is the only thing that sets its age.
    const STARTED_SECS_AGO: u32 = 100;

    struct Voyager {
        app: App,
        ship: Entity,
        start: u32,
        frames: f32,
    }

    impl Voyager {
        /// A ship with a 2700-frame sequence on a clock that does not run.
        fn new() -> Self {
            let mut clock = VanaClock::default();
            clock.freeze(kuluu_render_core::vana_time::ClockHoldOrigin::DebugRow);
            let since_epoch =
                clock.earth_unix_now() - kuluu_render_core::vana_time::EARTH_EPOCH_UNIX as f64;
            let start = since_epoch as u32 - STARTED_SECS_AGO;
            let frames = (since_epoch - f64::from(start)) as f32
                * kuluu_render_effects::scheduler_runtime::ROUTINE_FPS;
            let mut leg = stage(0, *b"path", PATH_FORWARD, 0);
            leg.stage.duration_frames = DEPARTURE_FRAMES as _;
            let asset = TransportAsset {
                routines: [*b"seq0", *b"seq1"]
                    .map(|name| Scheduler {
                        name,
                        stages: vec![leg],
                    })
                    .into(),
                paths: HashMap::from([(
                    *b"path",
                    Spline::new(vec![[0.0, 0.0, 0.0], [270.0, 0.0, 0.0]]).unwrap(),
                )]),
                ..Default::default()
            };
            let mut app = App::new();
            app.insert_resource(clock)
                .init_resource::<EntityTable>()
                .add_systems(Update, pose_transports);
            let ship = app
                .world_mut()
                .spawn((
                    WorldEntity {
                        id: SIZE4_ID,
                        act_index: 1,
                        kind: kuluu_snapshot::EntityKind::Npc,
                    },
                    asset,
                    TransportPlayback::default(),
                    RenderedTransportPose::default(),
                    Transform::default(),
                    Visibility::default(),
                ))
                .id();
            Self {
                app,
                ship,
                start,
                frames,
            }
        }

        /// Sends the entity and poses it with the sequence `age` frames old.
        fn pose(&mut self, animation: u8, status: u8, age: f32) -> Visibility {
            let mut entity = size4_entity(animation, status);
            entity.look = Some(EntityLook::Transport {
                size: MODEL_SHIP,
                model_id: Some(0x13B),
                animation_start: Some(self.start),
                travel_secs: None,
            });
            self.app
                .world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&entity);
            let mut playback = self
                .app
                .world_mut()
                .get_mut::<TransportPlayback>(self.ship)
                .unwrap();
            playback.key = Some((animation, Some(self.start)));
            playback.offset_frames = self.frames - age;
            self.app.update();
            *self.app.world().get::<Visibility>(self.ship).unwrap()
        }

        fn x(&self) -> f32 {
            self.app
                .world()
                .get::<RenderedTransportPose>(self.ship)
                .unwrap()
                .pos
                .x
        }
    }

    #[test]
    fn a_drawn_ship_stays_until_its_sequence_ends() {
        let mut ship = Voyager::new();
        let departing = FIRST_SHIP_ANIMATION + 1;
        assert_eq!(
            ship.pose(departing, status_type::NORMAL, 100.0),
            Visibility::Inherited
        );
        assert_eq!(
            ship.pose(departing, status_type::DISAPPEAR, 2310.0),
            Visibility::Inherited
        );
        let at_2310 = ship.x();
        assert!((at_2310 - 231.0).abs() < 0.01, "{at_2310}");
        assert_eq!(
            ship.pose(departing, status_type::DISAPPEAR, 2699.0),
            Visibility::Inherited
        );
        assert!(ship.x() > at_2310 + 38.0, "still moving");
        assert_eq!(
            ship.pose(departing, status_type::DISAPPEAR, DEPARTURE_FRAMES),
            Visibility::Hidden
        );
    }

    fn event_place(app: &mut App, turn: [Option<i32>; 3]) {
        let mut event = CutsceneActorState::default();
        event.place_model(SIZE4_ID, Vec3::new(7.0, 3.0, -5.0), 1024);
        event.turn_model(SIZE4_ID, turn);
        app.insert_resource(event);
    }

    /// The reference reads the event place only when no path stage holds the ship.
    #[test]
    fn an_event_places_a_ship_whose_path_is_over() {
        let sequence = FIRST_SHIP_ANIMATION + 1;
        let mut ship = Voyager::new();
        event_place(&mut ship.app, [None; 3]);
        ship.pose(sequence, status_type::NORMAL, 100.0);
        assert!((ship.x() - 10.0).abs() < 0.01, "on its path: {}", ship.x());

        ship.pose(sequence, status_type::NORMAL, DEPARTURE_FRAMES + 60.0);
        let drawn = *ship.app.world().get::<Transform>(ship.ship).unwrap();
        let placed = native_model_transform(Vec3::new(7.0, -3.0, 5.0), std::f32::consts::FRAC_PI_2);
        assert!(drawn.translation.abs_diff_eq(placed.translation, 1e-3));
        assert!(drawn.rotation.angle_between(placed.rotation) < 1e-3);

        ship.app
            .world_mut()
            .resource_mut::<CutsceneActorState>()
            .clear();
        ship.pose(sequence, status_type::NORMAL, DEPARTURE_FRAMES + 60.0);
        assert!((ship.x() - server_x()).abs() < 0.01, "at the server place");
    }

    fn server_x() -> f32 {
        size4_entity(FIRST_SHIP_ANIMATION, status_type::NORMAL)
            .pos
            .x
    }

    #[test]
    fn a_ship_stands_at_its_server_place_once_its_path_ends() {
        assert!((server_x() - 270.0).abs() > 1.0, "the two places differ");
        let mut ship = Voyager::new();
        ship.pose(
            FIRST_SHIP_ANIMATION,
            status_type::NORMAL,
            DEPARTURE_FRAMES - 1.0,
        );
        assert!((ship.x() - 269.9).abs() < 0.01, "{}", ship.x());
        ship.pose(FIRST_SHIP_ANIMATION, status_type::NORMAL, DEPARTURE_FRAMES);
        assert!((ship.x() - server_x()).abs() < 0.01, "{}", ship.x());

        let mut departed = Voyager::new();
        let sequence = FIRST_SHIP_ANIMATION + 1;
        departed.pose(sequence, status_type::DISAPPEAR, DEPARTURE_FRAMES);
        assert!((departed.x() - 270.0).abs() < 0.01, "{}", departed.x());
    }

    /// The first stage has no turn, the second turns the ship to +z, and the third has none.
    #[test]
    fn a_path_stage_without_a_turn_keeps_the_last_angles() {
        let asset = |gap: u32| TransportAsset {
            routines: vec![Scheduler {
                name: *b"seq0",
                stages: vec![
                    stage(0, *b"side", PATH_FORWARD, 0),
                    stage(60, *b"path", PATH_FORWARD | PATH_FACE_DIRECTION, 0),
                    stage(120 + gap, *b"side", PATH_FORWARD, 0),
                ],
            }],
            paths: HashMap::from([
                (
                    *b"side",
                    Spline::new(vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]).unwrap(),
                ),
                (
                    *b"path",
                    Spline::new(vec![[0.0, 0.0, 0.0], [0.0, 0.0, 10.0]]).unwrap(),
                ),
            ]),
            ..Default::default()
        };
        let at =
            |gap, frame| transport_pose(&asset(gap), FIRST_SHIP_ANIMATION, frame, 0.0).unwrap();
        assert_eq!(at(0, 30.0).turn, None);
        let turned = at(0, 90.0).turn.unwrap().yaw;
        assert!((at(0, 150.0).turn.unwrap().yaw - turned).abs() < 1e-3);
        assert!(at(2, 121.0).running, "two frames do not break the path");
        assert!((at(2, 150.0).turn.unwrap().yaw - turned).abs() < 1e-3);
        assert!(!at(600, 121.0).running, "a stop between two legs");
        assert_eq!(at(600, 750.0).turn, None);

        let mut ship = Voyager::new();
        let sequence = FIRST_SHIP_ANIMATION;
        event_place(&mut ship.app, [None, Some(512), None]);
        ship.pose(sequence, status_type::NORMAL, DEPARTURE_FRAMES);
        let yaw = |ship: &Voyager| {
            ship.app
                .world()
                .get::<RenderedTransportPose>(ship.ship)
                .unwrap()
                .yaw
        };
        let drawn = yaw(&ship);
        assert!((drawn - std::f32::consts::FRAC_PI_4).abs() < 1e-3);
        ship.pose(sequence, status_type::NORMAL, 100.0);
        assert!((yaw(&ship) - drawn).abs() < 1e-5, "{}", yaw(&ship));
    }

    #[test]
    fn a_ship_with_a_named_hull_mesh_eases_its_event_turn() {
        for (eases_turn, frames, left) in [
            (true, 1.0, 7.0 / 8.0),
            (true, 2.0, 49.0 / 64.0),
            (false, 1.0, 0.0),
        ] {
            let mut ship = Voyager::new();
            ship.app
                .world_mut()
                .get_mut::<TransportAsset>(ship.ship)
                .unwrap()
                .eases_turn = eases_turn;
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_secs_f32(frames / ROUTINE_FPS));
            ship.app.insert_resource(time);
            let yaw = |ship: &Voyager| {
                ship.app
                    .world()
                    .get::<RenderedTransportPose>(ship.ship)
                    .unwrap()
                    .yaw
            };
            event_place(&mut ship.app, [None; 3]);
            ship.pose(0, status_type::NORMAL, 0.0);
            let first = yaw(&ship);
            assert!(
                (first - std::f32::consts::FRAC_PI_2).abs() < 1e-3,
                "{first}"
            );

            event_place(&mut ship.app, [None, Some(0), None]);
            ship.pose(0, status_type::NORMAL, 0.0);
            assert!((yaw(&ship) - first * left).abs() < 1e-3, "{}", yaw(&ship));
        }
    }

    #[test]
    fn a_turn_eases_the_short_way_round() {
        let turn = eased_turn(
            [0.0, 0.1, 0.0],
            [0.0, std::f32::consts::TAU - 0.1, 0.0],
            1.0,
        );
        assert!((turn[1] - 0.075).abs() < 1e-5, "{turn:?}");
    }

    #[test]
    fn only_a_drawn_running_sequence_holds_a_departed_ship() {
        let departing = FIRST_SHIP_ANIMATION + 1;
        let drawn = || {
            let mut ship = Voyager::new();
            ship.pose(departing, status_type::NORMAL, 100.0);
            assert_eq!(
                ship.pose(departing, status_type::DISAPPEAR, 101.0),
                Visibility::Inherited,
                "a drawn sequence holds"
            );
            ship
        };

        assert_eq!(
            Voyager::new().pose(departing, status_type::DISAPPEAR, 100.0),
            Visibility::Hidden,
            "first seen departed"
        );
        assert_eq!(
            drawn().pose(departing, status_type::INVISIBLE, 102.0),
            Visibility::Hidden
        );
        assert_eq!(
            drawn().pose(FIRST_SHIP_ANIMATION, status_type::DISAPPEAR, 102.0),
            Visibility::Hidden,
            "a new animation"
        );
        let mut ship = drawn();
        ship.app
            .world_mut()
            .resource_mut::<EntityTable>()
            .set_cutscene_shown(SIZE4_ID, false);
        assert_eq!(
            ship.pose(departing, status_type::DISAPPEAR, 102.0),
            Visibility::Hidden,
            "an event hide"
        );
    }
}
