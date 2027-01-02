#![cfg(not(target_arch = "wasm32"))]

//! Door-type actors. A door's FourCC is at once the `BlockID` of its `_`/`@` MZB
//! placement group, the name of the zone-DAT directory holding its routines, and
//! the key those two are joined on; the server sends only which state it is in,
//! on the entity animation byte (`enum ANIMATIONTYPE`,
//! vendor/server/data/enums/animation.yaml).
//!
//! A FourCC without a placement group is a prop, such as a street lamp. Its
//! `evst`/`eved` routines run effects instead of posing leaves
//! (docs/door-type-lamp-light-routines-static-research-20261205.md).

mod event_routine;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::camera::primitives::Aabb;
use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};

use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::mzb;
use ffxi_dat::scheduler::{StageKind, MODEL_TRANSFORM_SUBCHUNK_SLOTS};
use ffxi_dat::zone_interaction::{self, ZoneInteraction};
use ffxi_dat::DatRoot;
use ffxi_proto::decode::animation::{self, EVENT_DOOR_STATUSES};
use ffxi_proto::decode::DoorId;
use kuluu_snapshot::EntityLook;

use crate::target_cursor::TargetCursorAnchor;
use kuluu_render_actors::scene::TrackedEntities;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};
use kuluu_render_effects::scheduler_runtime::{
    cutscene_actor_server_id, flush_active_scheduler_inserts, parse_action_tree, ActionAssets,
    ActiveScheduler, ActiveSchedulers, CutsceneMotionDone, RoutineTree, SchedulerStageEvent,
    ROUTINE_FPS,
};
use kuluu_render_gfx::weather_transition::{
    reset_weather_table, WeatherTableSelection, REAL_SECS_PER_VANA_MINUTE,
};
pub use kuluu_render_gfx::zone_spawn_tags::{
    leaf_slots, DoorLeafKey, DoorPose, ZoneDoorLeaf, ZoneDoorMesh,
};

// A door actor with a keyed MZB placement group swings it. One without is a prop, such as a
// street lamp, whose routines light it. FFXiMain.dll 30261102_0 picks the routine set by
// that group lookup alone (VA 0x100ACBA0 and VA 0x1017AD90,
// docs/door-type-lamp-light-routines-static-research-20261205.md rule 1).
//
// The swing set. LSB broadcasts `xi::Animation::OpenDoor` = 8 and `CloseDoor` = 9
// (vendor/server/src/map/transports/ship.cpp). Southern San d'Oria's Chocobo Stables door
// is `/t_sa/door/_6ey/{open,clos}`. Most arrival routines are brief rather than instant:
// 5346 of 7524 transform stages corpus-wide run 2 frames and 2032 run 0.
const SWING_ROUTINES: DoorRoutines = DoorRoutines {
    open: *b"open",
    close: *b"clos",
    arrive_open: *b"into",
    arrive_close: *b"intc",
};

// The prop set. Lower Jeuno's lamp `_l00` keeps it nested as `ligh/evst` and so on.
const PROP_ROUTINES: DoorRoutines = DoorRoutines {
    open: *b"evst",
    close: *b"eved",
    arrive_open: *b"ints",
    arrive_close: *b"inte",
};

// Animation bytes that make an arriving door run its arrival-open routine. Every other byte
// runs arrival-close (VA 0x10090597, rule 2). Only 8 has a name in `animation`. The flag
// that 45 adds is not traced and is not modelled.
const ARRIVES_OPEN: [u8; 4] = [animation::OPEN_DOOR, 26, 29, 45];

// Animation bytes whose change runs the open routine or the close routine; every other change
// runs nothing (status dispatcher 0x1008C6C0, table 0x1008CC9C,
// docs/transport-portal-event-cause-specs-implement-8d80-w13-20261223.json). The flag of 45 is
// not modelled.
const OPENS_ON_CHANGE: [u8; 4] = [animation::OPEN_DOOR, 26, 29, 45];
const CLOSES_ON_CHANGE: [u8; 4] = [animation::CLOSE_DOOR, 27, 30, 46];

/// A door NPC entity, tagged once its FourCC has been matched to a routine set.
#[derive(Component, Debug, Clone, Copy)]
pub struct ZoneDoorNpc {
    pub four_cc: u32,

    /// Last animation byte the server sent.
    pub animation: u8,

    /// The status whose routine ran last: [`Self::event_animation`] while the event holds
    /// one, else [`Self::kept_status`], else [`Self::animation`]. The server repeats its
    /// byte on every 0x0E, so only a change of this status is an event.
    pub applied: u8,

    /// Last StatusEvent the running event wrote for this door (the 0x4C/0x4D/0x4F
    /// cues, research/XiEvents/OpCodes/0x004C.md, 0x004D.md, 0x004F.md).
    /// It takes priority over the wire byte until the event ends.
    pub event_animation: Option<u8>,

    /// The status of a door that an ended event kept, until [`Self::animation`] changes. The
    /// session writes it to the entity; this covers the frames before that snapshot arrives.
    pub kept_status: Option<u8>,
}

/// The four routine names one kind of door runs.
#[derive(Debug, Clone, Copy)]
struct DoorRoutines {
    open: [u8; 4],
    close: [u8; 4],
    arrive_open: [u8; 4],
    arrive_close: [u8; 4],
}

/// How a door actor presents its animation byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorKind {
    /// The FourCC keys an MZB placement group, whose leaves the routines pose.
    Swing,
    /// No placement group. The routines run effects only, such as a street lamp's glow.
    Prop,
}

impl DoorKind {
    fn routines(self) -> DoorRoutines {
        match self {
            Self::Swing => SWING_ROUTINES,
            Self::Prop => PROP_ROUTINES,
        }
    }
}

/// One zone-DAT door directory. Its assets are read from the whole directory tree, so a
/// routine's generators, meshes, sprites, keyframes, textures and sounds resolve against the
/// directory, and its routines resolve nearest-first through
/// [`ActionAssets::routine_tree`].
#[derive(Debug, Clone)]
pub struct DoorDir {
    pub kind: DoorKind,
    /// The directory name, which is the door's FourCC.
    root: [u8; 4],
    /// The directory's place among the zone DAT's door directories, in file order.
    order: usize,
    pub assets: Arc<ActionAssets>,
}

impl DoorDir {
    fn new(node: &ChunkNode<'_>, kind: DoorKind, order: usize) -> Self {
        let (_schedulers, mut assets, _cameras) = parse_action_tree(node);
        assets.routine_tree = RoutineTree::from_dir(node);
        Self {
            kind,
            root: node.chunk.name,
            order,
            assets: Arc::new(assets),
        }
    }

    /// A directory that holds `routines` directly and no other assets.
    #[cfg(test)]
    fn from_routines(
        kind: DoorKind,
        root: [u8; 4],
        routines: Vec<ffxi_dat::scheduler::Scheduler>,
    ) -> Self {
        let mut assets = ActionAssets::default();
        for routine in routines {
            assets.routine_tree.push(vec![root], routine);
        }
        Self {
            kind,
            root,
            order: 0,
            assets: Arc::new(assets),
        }
    }

    fn has(&self, name: &[u8; 4]) -> bool {
        self.assets
            .routine_tree
            .resolve(&[self.root], name)
            .is_some()
    }

    /// The routine named `name`, found nearest-first from the directory root.
    fn active(&self, name: &[u8; 4]) -> Option<ActiveScheduler> {
        ActiveScheduler::from_tree(&self.assets.routine_tree, &[self.root], name)
    }

    /// The routine to run for `animation`. On arrival a missing arrival routine falls back to
    /// the open or close routine (rule 2). A change runs only the routines of rule 3.
    fn routine_for(&self, animation: u8, on_arrival: bool) -> Option<[u8; 4]> {
        let names = self.kind.routines();
        let (arrival, animated) = if on_arrival {
            if ARRIVES_OPEN.contains(&animation) {
                (Some(names.arrive_open), names.open)
            } else {
                (Some(names.arrive_close), names.close)
            }
        } else if OPENS_ON_CHANGE.contains(&animation) {
            (None, names.open)
        } else if CLOSES_ON_CHANGE.contains(&animation) {
            (None, names.close)
        } else {
            return None;
        };
        arrival
            .filter(|name| self.has(name))
            .or_else(|| self.has(&animated).then_some(animated))
    }
}

#[derive(Debug, Clone, Copy)]
struct LeafTween {
    from: Vec3,
    to: Vec3,
    elapsed_frames: f32,
    duration_frames: f32,
}

impl LeafTween {
    fn value(&self) -> Vec3 {
        if self.duration_frames <= 0.0 {
            return self.to;
        }
        self.from.lerp(
            self.to,
            (self.elapsed_frames / self.duration_frames).clamp(0.0, 1.0),
        )
    }

    fn finished(&self) -> bool {
        self.elapsed_frames >= self.duration_frames
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct LeafMotion {
    pose: DoorPose,
    rotation: Option<LeafTween>,
    translation: Option<LeafTween>,
}

impl LeafMotion {
    fn animating(&self) -> bool {
        self.rotation.is_some() || self.translation.is_some()
    }

    /// Begin a stage: it interpolates from wherever the leaf is *now* to
    /// `target` over `duration_frames`, which is how a routine chains two stages
    /// on one slot (Mea's `_pmd` lift creeps 1 yalm, then runs the last 9).
    fn start(&mut self, kind: StageKind, target: Vec3, duration_frames: f32) {
        let tween = LeafTween {
            from: self.axis(kind),
            to: target,
            elapsed_frames: 0.0,
            duration_frames,
        };
        match kind {
            StageKind::ModelRotation => self.rotation = Some(tween),
            StageKind::ModelTranslation => self.translation = Some(tween),
            _ => return,
        }
        self.advance(0.0);
    }

    fn snap(&mut self, kind: StageKind, target: Vec3) {
        self.start(kind, target, 0.0);
    }

    fn axis(&self, kind: StageKind) -> Vec3 {
        match kind {
            StageKind::ModelRotation => self.pose.rotation,
            _ => self.pose.translation,
        }
    }

    fn advance(&mut self, frames: f32) {
        if let Some(t) = &mut self.rotation {
            t.elapsed_frames += frames;
            self.pose.rotation = t.value();
            if t.finished() {
                self.rotation = None;
            }
        }
        if let Some(t) = &mut self.translation {
            t.elapsed_frames += frames;
            self.pose.translation = t.value();
            if t.finished() {
                self.translation = None;
            }
        }
    }
}

#[derive(Resource, Default)]
pub struct ZoneDoors {
    /// DAT file the routines came from; a zone warp keeps `AppPhase::InGame`, so
    /// this — not an `OnExit` — is what scopes the state to one zone (same
    /// pattern as `MzbCollisionGeometry::source_file_id`).
    source_file_id: Option<u32>,
    dirs: HashMap<u32, DoorDir>,
    leaves: HashMap<DoorLeafKey, LeafMotion>,
    /// Absolute FFXI-space height a lift's `@` group currently sits at, keyed by
    /// FourCC; `crate::elevators` owns the value, the leaf pass applies it.
    platform_heights: HashMap<u32, f32>,
    collision_rects: Vec<ZoneInteraction>,
    load: Option<Task<DoorZoneData>>,
    /// Set when a map's directories have loaded, until the doors on hand take their arrival
    /// pose in that map.
    arrivals_due: bool,
}

#[derive(Default)]
struct DoorZoneData {
    dirs: HashMap<u32, DoorDir>,
    collision_rects: Vec<ZoneInteraction>,
}

impl DoorZoneData {
    fn parse(bytes: &[u8]) -> Self {
        Self {
            dirs: door_dirs(bytes),
            collision_rects: zone_interaction::from_dat(bytes)
                .unwrap_or_default()
                .into_iter()
                .filter(ZoneInteraction::is_door)
                .collect(),
        }
    }
}

impl ZoneDoors {
    pub fn from_dat(bytes: &[u8]) -> Self {
        let data = DoorZoneData::parse(bytes);
        Self {
            dirs: data.dirs,
            collision_rects: data.collision_rects,
            ..Self::default()
        }
    }

    pub fn collision_rects(&self) -> &[ZoneInteraction] {
        &self.collision_rects
    }

    pub fn pose(&self, key: DoorLeafKey) -> DoorPose {
        self.leaves.get(&key).map(|m| m.pose).unwrap_or_default()
    }

    pub fn set_platform_height(&mut self, four_cc: u32, y: f32) {
        self.platform_heights.insert(four_cc, y);
    }

    pub fn clear_platform_height(&mut self, four_cc: u32) {
        self.platform_heights.remove(&four_cc);
    }

    /// Whether `four_cc` is a lift platform group with a known height.
    pub fn is_platform(&self, four_cc: u32) -> bool {
        self.platform_heights.contains_key(&four_cc)
    }

    pub fn leaf_pose(&self, leaf: &ZoneDoorLeaf) -> DoorPose {
        let mut pose = self.pose(leaf.key());
        if let Some(&y) = self.platform_heights.get(&leaf.four_cc) {
            let base = leaf.posed_transform(DoorPose::default());
            let mut translated = base.transform_point3(pose.translation);
            translated.y = leaf.world_offset.y - y;
            pose.translation = base.inverse().transform_point3(translated);
        }
        pose
    }

    pub fn dir(&self, four_cc: u32) -> Option<&DoorDir> {
        self.dirs.get(&four_cc)
    }

    /// The first door directory in file order that holds the routine `key`.
    fn first_holding(&self, key: &[u8; 4]) -> Option<&DoorDir> {
        self.dirs
            .values()
            .filter(|dir| dir.has(key))
            .min_by_key(|dir| dir.order)
    }

    /// Return one group's leaves to their authored placement pose.
    fn rest_group(&mut self, four_cc: u32) {
        self.leaves.retain(|(group, _), _| *group != four_cc);
    }

    fn clear_zone_state(&mut self) {
        self.dirs.clear();
        self.leaves.clear();
        self.platform_heights.clear();
        self.collision_rects.clear();
        self.load = None;
    }
}

/// The FourCC as the four characters that name its DAT directory, for logs.
fn door_label(four_cc: u32) -> String {
    DoorId::new(four_cc.to_le_bytes()).map_or_else(|| four_cc.to_string(), |id| id.to_string())
}

fn door_four_cc(look: Option<&EntityLook>) -> Option<u32> {
    match look {
        Some(EntityLook::Door { door_id, .. }) => DoorId::new((*door_id)?).map(DoorId::block_id),
        _ => None,
    }
}

/// Every door directory in a zone DAT, keyed by its FourCC read little-endian —
/// the byte order `MmbPlacement::block_id` and [`DoorId::block_id`] both use.
///
/// A directory qualifies when it sits in a `door` directory and its subtree holds a door
/// routine of either kind, or when it holds `open` or `clos` itself. Its kind comes from the
/// keyed placement groups of the same DAT's MZB. A DAT without a readable MZB marks a
/// directory with `open` or `clos` anywhere in its subtree as a swinging door.
pub fn door_dirs(bytes: &[u8]) -> HashMap<u32, DoorDir> {
    fn holds_routine(node: &ChunkNode<'_>, names: &[[u8; 4]], deep: bool) -> bool {
        node.children
            .iter()
            .any(|child| match ChunkKind::from_u8(child.chunk.kind) {
                Some(ChunkKind::Scheduler) => names.contains(&child.chunk.name),
                Some(ChunkKind::Rmp) => deep && holds_routine(child, names, deep),
                _ => false,
            })
    }
    fn walk(
        node: &ChunkNode<'_>,
        in_door_dir: bool,
        groups: Option<&HashSet<u32>>,
        out: &mut HashMap<u32, DoorDir>,
    ) {
        let swing = [SWING_ROUTINES.open, SWING_ROUTINES.close];
        let any_door_routine = [SWING_ROUTINES, PROP_ROUTINES]
            .map(|r| [r.open, r.close, r.arrive_open, r.arrive_close])
            .concat();
        for child in &node.children {
            if child.children.is_empty() {
                continue;
            }
            if (in_door_dir && holds_routine(child, &any_door_routine, true))
                || holds_routine(child, &swing, false)
            {
                let four_cc = u32::from_le_bytes(child.chunk.name);
                let keyed = match groups {
                    Some(groups) => groups.contains(&four_cc),
                    None => holds_routine(child, &swing, true),
                };
                let kind = if keyed {
                    DoorKind::Swing
                } else {
                    DoorKind::Prop
                };
                out.insert(four_cc, DoorDir::new(child, kind, out.len()));
            }
            walk(child, child.chunk.name == *b"door", groups, out);
        }
    }
    let groups = keyed_group_ids(bytes);
    let mut out = HashMap::new();
    let root = walk_tree(bytes);
    walk(&root, false, groups.as_ref(), &mut out);
    if !out.is_empty() {
        let (_, zone, _) = kuluu_render_effects::scheduler_runtime::parse_action_tree(&root);
        for dir in out.values_mut() {
            if let Some(assets) = Arc::get_mut(&mut dir.assets) {
                inherit_zone_resources(assets, &zone);
            }
        }
    }
    out
}

/// Give a door directory the meshes and textures its generators name but its own subtree does
/// not hold. The retail tree is one merged filesystem and a linked-resource lookup widens past
/// the directory, so a door generator links the zone effect directory's resources. Promyvion-Holla
/// `_0g1/snwg` holds the generators `mar1` and `mawa` but neither their `maru` D3m nor their
/// `wpw1` MMB, which sit under `/d_ho/effe`
/// (docs/paired-door-dwfc417-impl-door2-w98-20261206.json, "mar1" and "mawa").
/// A resource the door directory holds keeps its own copy.
///
/// A D3m, sprite sheet or weighted mesh brings its texture link, which the reference resolves in
/// the folder of the mesh, not of the generator. The Castle Oztroja torch sheets `h_c ` and
/// `kem1` lie in `d_oz/effe` beside their textures
/// (docs/missing-texture-stage-tables-implement-084c-w801-20261227.json).
fn inherit_zone_resources(door: &mut ActionAssets, zone: &ActionAssets) {
    /// Returns the keys that `door` took from `zone`.
    fn fill<K: Clone + Eq + std::hash::Hash, V: Clone>(
        door: &mut HashMap<K, V>,
        zone: &HashMap<K, V>,
    ) -> Vec<K> {
        let mut inherited = Vec::new();
        for (key, value) in zone {
            if let Entry::Vacant(slot) = door.entry(key.clone()) {
                slot.insert(value.clone());
                inherited.push(key.clone());
            }
        }
        inherited
    }
    let linked = [
        (ChunkKind::D3m, fill(&mut door.d3ms, &zone.d3ms)),
        (
            ChunkKind::SpriteSheet,
            fill(&mut door.sprite_sheets, &zone.sprite_sheets),
        ),
        (
            ChunkKind::WeightedMesh,
            fill(
                &mut door.weighted_meshes_by_name,
                &zone.weighted_meshes_by_name,
            ),
        ),
    ];
    for (kind, names) in linked {
        for name in names {
            let key = (kind as u8, name);
            if let Some(link) = zone.texture_links.flat.get(&key) {
                door.texture_links.flat.insert(key, link.clone());
            }
        }
    }
    fill(&mut door.mmbs, &zone.mmbs);
    fill(&mut door.images, &zone.images);
    fill(&mut door.images_by_name, &zone.images_by_name);
    fill(
        &mut door.images_by_qualified_name,
        &zone.images_by_qualified_name,
    );
}

/// The FourCC of every keyed placement group in the DAT's MZB chunks, or `None` when the
/// DAT has no MZB that parses.
fn keyed_group_ids(bytes: &[u8]) -> Option<HashSet<u32>> {
    let mut ids: Option<HashSet<u32>> = None;
    for chunk in ffxi_dat::walk(bytes).filter_map(Result::ok) {
        if chunk.kind != ChunkKind::Mzb as u8 {
            continue;
        }
        let Ok(plain) = mzb::decrypt(chunk.data) else {
            continue;
        };
        let Ok(header) = mzb::MzbHeader::parse(&plain) else {
            continue;
        };
        let Ok(placements) = mzb::parse_mmb_placements(&plain, &header) else {
            continue;
        };
        ids.get_or_insert_default().extend(
            mzb::underscore_at_groups(&placements)
                .into_iter()
                .map(|group| group.four_cc),
        );
    }
    ids
}

fn load_door_dirs(root: &DatRoot, file_id: u32) -> DoorZoneData {
    let bytes = root
        .resolve(file_id)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .unwrap_or_default();
    let parsed = ZoneDoors::from_dat(&bytes);
    DoorZoneData {
        dirs: parsed.dirs,
        collision_rects: parsed.collision_rects,
    }
}

pub fn sync_zone_door_dirs(
    scene_state: Res<SceneState>,
    mut doors: ResMut<ZoneDoors>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    let current = effective_zone_file_id(&scene_state.snapshot);
    if current != doors.source_file_id {
        doors.source_file_id = current;
        doors.clear_zone_state();
        if let Some(file_id) = current {
            let root = root.clone();
            doors.load = Some(
                AsyncComputeTaskPool::get().spawn(async move { load_door_dirs(&root, file_id) }),
            );
        }
    }

    let Some(task) = &mut doors.load else { return };
    let Some(data) = future::block_on(future::poll_once(task)) else {
        return;
    };
    info!(
        "zone_doors: DAT {:?} → {} animated door group(s)",
        doors.source_file_id,
        data.dirs.len()
    );
    doors.dirs = data.dirs;
    doors.collision_rects = data.collision_rects;
    doors.load = None;
    doors.arrivals_due = true;
}

/// Starts a door's routine when the status it selects changes: the running event's status
/// while it holds one, else the server's animation byte.
///
/// The first sighting is not a change: the byte is the door's *state*, so a swinging
/// door that is already open when it comes into view takes the on-arrival pose
/// directly rather than swinging (and without its 0x0B sound). A prop runs its
/// arrival routine.
///
/// A scene map or the return from one is an arrival for each swinging door on hand, because
/// the reference builds every actor again for it. The door arrives with the server's status; a
/// status that the running event holds then swings it. A prop keeps the routine it runs: no
/// map change ends it here, so a second start would double its effects.
///
/// The enqueue is insert-or-push like the other dispatchers: a door routine
/// alongside another running routine on the same entity runs concurrently. Each
/// door routine carries its directory's assets, so the entity's ActionAssets are
/// left alone.
pub fn trigger_zone_doors(
    scene_state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    mut pending_inserts: Local<std::collections::HashMap<Entity, Vec<ActiveScheduler>>>,
    mut doors: ResMut<ZoneDoors>,
    mut q_npc: Query<&mut ZoneDoorNpc>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut commands: Commands,
) {
    if doors.dirs.is_empty() {
        return;
    }
    let arrivals_due = doors.arrivals_due;
    if arrivals_due {
        doors.arrivals_due = false;
    }
    for wire in &scene_state.snapshot.entities {
        let Some(four_cc) = door_four_cc(wire.look.as_ref()) else {
            continue;
        };
        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        let arrives_again = arrivals_due
            && doors
                .dirs
                .get(&four_cc)
                .is_some_and(|dir| dir.kind == DoorKind::Swing);
        let (on_arrival, status) = match q_npc.get_mut(entity) {
            Ok(mut npc) => {
                if npc.animation != wire.animation {
                    npc.animation = wire.animation;
                    npc.kept_status = None;
                }
                if arrives_again {
                    npc.applied = npc.kept_status.unwrap_or(npc.animation);
                }
                let selected = npc
                    .event_animation
                    .or(npc.kept_status)
                    .unwrap_or(npc.animation);
                if arrives_again {
                    (true, npc.applied)
                } else if selected == npc.applied {
                    continue;
                } else {
                    npc.applied = selected;
                    (false, selected)
                }
            }
            Err(_) => {
                commands.entity(entity).try_insert(ZoneDoorNpc {
                    four_cc,
                    animation: wire.animation,
                    applied: wire.animation,
                    event_animation: None,
                    kept_status: None,
                });
                (true, wire.animation)
            }
        };

        debug!(
            door = door_label(four_cc),
            animation = status,
            "zone_doors: door state"
        );

        if on_arrival {
            // Retail rebuilds `UnderscoreAtStructs` from the placement table when
            // the zone loads, so a group the server does not report as open is at
            // its authored pose — including after a relog into a zone this
            // resource still holds swung leaves for.
            doors.rest_group(four_cc);
        }
        let Some(dir) = doors.dirs.get(&four_cc) else {
            continue;
        };
        let Some(routine) = dir.routine_for(status, on_arrival) else {
            continue;
        };
        let label = door_label(four_cc);
        // A prop's arrival routine runs like any other: a lamp lit on arrival fades its glow
        // in rather than appearing lit (rule 2, Observable specification).
        if on_arrival && dir.kind == DoorKind::Swing {
            let offsets = final_offsets(dir, &routine);
            let applied = offsets.len();
            for (subchunk, kind, value) in offsets {
                doors
                    .leaves
                    .entry((four_cc, subchunk))
                    .or_default()
                    .snap(kind, value);
            }
            debug!(
                "zone_doors: {label} arrives at {} — snapped {applied} slot(s)",
                String::from_utf8_lossy(&routine)
            );
            continue;
        }
        swing_door(dir, &routine, entity, entity, &mut commands);
        info!(
            "zone_doors: {label} runs {}",
            String::from_utf8_lossy(&routine)
        );
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

/// Starts the routine an s2c 0x038 names for a door actor. The reference searches the zone
/// model DAT's tree in file order and takes the first routine of that name, with no global
/// fallback (docs/server-routine-door-reaction-specs-implement-8d80-w7-20261223.json).
/// The door's recorded animation byte does not change, so the next 0x00E still acts.
pub fn trigger_server_door_routines(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    scene_state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    doors: Res<ZoneDoors>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
            actor_id,
            target_id,
            key,
            zone_dat: false,
            ..
        } = *ev
        else {
            continue;
        };
        let is_door = scene_state
            .snapshot
            .entities
            .iter()
            .any(|e| e.id == actor_id && matches!(e.look, Some(EntityLook::Door { .. })));
        let (true, Some(&actor), Some(&target)) = (
            is_door,
            tracked.by_id.get(&actor_id),
            tracked.by_id.get(&target_id),
        ) else {
            continue;
        };
        let Some(dir) = doors.first_holding(&key) else {
            continue;
        };
        swing_door(dir, &key, actor, target, &mut commands);
    }
}

/// The player confirmed leaving through the Mog House door.
#[derive(Message, Debug, Clone, Copy)]
pub struct MogHouseExitChosen;

/// Runs the `open` routine of the Mog House model's door on the door actor.
/// Its sound stage requests the cue the reference played on a confirmed exit
/// and floor change
/// (docs/mog-house-entry-audio-paired-implement-084c-w17-20261223.json,
/// `cue_source`). The reference swings both leaves open on those choices
/// (docs/mog-house-door-leaf-and-refused-talk-observations-implement-084c-w29-20261224.json,
/// `case_a_door_leaf`). Unverified lead: the routine is the one the model DAT
/// holds, but no reference trace named it as the caller.
pub fn run_mog_house_door_routine(
    mut chosen: MessageReader<MogHouseExitChosen>,
    tracked: Res<TrackedEntities>,
    doors: Res<ZoneDoors>,
    mut commands: Commands,
) {
    for _ in chosen.read() {
        let (Some(&door), Some(dir)) = (
            tracked.by_id.get(&kuluu_snapshot::MH_DOOR_NPC_ID),
            doors.first_holding(&SWING_ROUTINES.open),
        ) else {
            warn!("zone_doors: no Mog House door routine to run");
            continue;
        };
        commands.entity(door).try_insert(ZoneDoorNpc {
            four_cc: u32::from_le_bytes(dir.root),
            animation: animation::OPEN_DOOR,
            applied: animation::OPEN_DOOR,
            event_animation: None,
            kept_status: None,
        });
        swing_door(dir, &SWING_ROUTINES.open, door, door, &mut commands);
    }
}

/// How far up the Mog House door's leaves the target arrow's tip rests, from the
/// sill. Measured on the reference's closed doors: 0.42 on 2F and 0.50 on 1F
/// (docs/mog-house-door-arrow-and-names-reference-implement-084c-w65-20261224.json,
/// `door_arrow`).
const MH_DOOR_CURSOR_HEIGHT: f32 = 0.46;

/// The arrow's point on a door whose leaf corners, shut and in world space, are
/// `corners`: centred across the leaves at [`MH_DOOR_CURSOR_HEIGHT`].
fn door_cursor_point(corners: impl Iterator<Item = Vec3>) -> Option<Vec3> {
    let (min, max) = corners
        .map(|c| (c, c))
        .reduce(|(min, max), (c, _)| (min.min(c), max.max(c)))?;
    let centre = (min + max) * 0.5;
    Some(Vec3::new(
        centre.x,
        min.y + (max.y - min.y) * MH_DOOR_CURSOR_HEIGHT,
        centre.z,
    ))
}

/// Gives the Mog House door actor the target arrow's point. The actor is a bare
/// point with no skeleton, so the point comes from the leaves of the model's door.
/// The shut pose keeps the arrow still while they swing.
pub fn anchor_mog_house_door_cursor(
    tracked: Res<TrackedEntities>,
    doors: Res<ZoneDoors>,
    leaves: Query<(&ZoneDoorMesh, &Aabb)>,
    anchors: Query<&TargetCursorAnchor>,
    mut commands: Commands,
) {
    let (Some(&door), Some(dir)) = (
        tracked.by_id.get(&kuluu_snapshot::MH_DOOR_NPC_ID),
        doors.first_holding(&SWING_ROUTINES.open),
    ) else {
        return;
    };
    let four_cc = u32::from_le_bytes(dir.root);
    let corners = leaves
        .iter()
        .filter(|(mesh, _)| mesh.0.four_cc == four_cc)
        .flat_map(|(mesh, aabb)| {
            let shut = mesh.0.posed_transform(DoorPose::default());
            let (centre, half) = (Vec3::from(aabb.center), Vec3::from(aabb.half_extents));
            (0..8).map(move |corner| {
                let side = |bit: u8| if corner & bit == 0 { -1.0 } else { 1.0 };
                shut.transform_point3(centre + half * Vec3::new(side(1), side(2), side(4)))
            })
        });
    let Some(point) = door_cursor_point(corners) else {
        return;
    };
    let anchor = TargetCursorAnchor(point);
    if anchors.get(door).ok() != Some(&anchor) {
        commands.entity(door).try_insert(anchor);
    }
}

/// The directory's `routine` aimed at `target`, carrying the directory's assets so its sound,
/// particle and stage 0x73 stages resolve against the directory.
fn door_routine(dir: &DoorDir, routine: &[u8; 4], target: Entity) -> Option<ActiveScheduler> {
    Some(
        dir.active(routine)?
            .with_target(Some(target))
            .with_assets(dir.assets.clone()),
    )
}

/// Enqueue `routine` on `entity`. A routine the directory does not hold enqueues nothing.
fn swing_door(
    dir: &DoorDir,
    routine: &[u8; 4],
    entity: Entity,
    target: Entity,
    commands: &mut Commands,
) {
    if let Some(active) = door_routine(dir, routine, target) {
        kuluu_render_effects::scheduler_runtime::enqueue_routine(commands, entity, active);
    }
}

/// Records authored event door state (research/XiEvents/OpCodes/0x004C.md).
/// [`trigger_zone_doors`] runs the routine of the status it selects. An event end releases
/// the state, and a door whose wire byte differs then swings back to it (0x1008EB72 to
/// 0x1008EC56, docs/transport-portal-event-cause-specs-implement-8d80-w13-20261223.json). A
/// door that the event kept holds its status instead
/// (docs/mog-garden-event-end-actor-budget-implement-084c-w370-20261225.json,
/// `rule_b_door_status`). A zone change or a disconnect drops both and runs nothing.
pub fn trigger_event_doors(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    scene_state: Res<SceneState>,
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    tracked: Res<TrackedEntities>,
    mut q_npc: Query<&mut ZoneDoorNpc>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    // A door that gets its component in this pass is not in the query yet.
    let mut inserted: std::collections::HashMap<Entity, ZoneDoorNpc> = Default::default();
    for ev in events.recent.iter().rev().take(new_count).rev() {
        match ev {
            kuluu_snapshot::ViewerEvent::CutsceneEnded => {
                for mut npc in &mut q_npc {
                    npc.event_animation = None;
                }
                for npc in inserted.values_mut() {
                    npc.event_animation = None;
                }
                continue;
            }
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => {
                for mut npc in &mut q_npc {
                    npc.event_animation = None;
                    npc.kept_status = None;
                    npc.applied = npc.animation;
                }
                for npc in inserted.values_mut() {
                    npc.event_animation = None;
                    npc.kept_status = None;
                }
                continue;
            }
            _ => {}
        }
        let kuluu_snapshot::ViewerEvent::Cutscene { cue } = *ev else {
            continue;
        };
        let (target, status, kept) = match cue {
            // A mount id names a mount, not a door state
            // (research/XiEvents/OpCodes/0x004C.md and its 0x4D/0x4F twins).
            kuluu_snapshot::CutsceneCue::Mount {
                target,
                status_event,
                mount_id: None,
            } => (target, status_event, false),
            kuluu_snapshot::CutsceneCue::DoorStatusKept { actor, status } => (actor, status, true),
            _ => continue,
        };
        if !EVENT_DOOR_STATUSES.contains(&status) {
            continue;
        }
        let Some(id) = cutscene_actor_server_id(table.self_id(), target) else {
            continue;
        };
        let Some(wire) = scene_state.snapshot.entities.iter().find(|e| e.id == id) else {
            continue;
        };
        let Some(four_cc) = door_four_cc(wire.look.as_ref()) else {
            continue;
        };
        let Some(&entity) = tracked.by_id.get(&id) else {
            continue;
        };
        let record = |npc: &mut ZoneDoorNpc| {
            if kept {
                npc.kept_status = Some(status);
            } else {
                npc.event_animation = Some(status);
            }
        };
        match q_npc.get_mut(entity) {
            Ok(mut npc) => record(&mut npc),
            Err(_) => record(inserted.entry(entity).or_insert(ZoneDoorNpc {
                four_cc,
                animation: wire.animation,
                applied: wire.animation,
                event_animation: None,
                kept_status: None,
            })),
        }
    }
    for (entity, npc) in inserted {
        commands.entity(entity).try_insert(npc);
    }
}

/// The pose a routine ends at, per addressed slot — what an on-arrival door
/// takes directly. Later stages on the same slot supersede earlier ones.
fn final_offsets(dir: &DoorDir, routine: &[u8; 4]) -> Vec<(u32, StageKind, Vec3)> {
    let Some(active) = dir.active(routine) else {
        return Vec::new();
    };
    let mut out: Vec<(u32, StageKind, Vec3)> = Vec::new();
    for timed in &active.stages {
        let Some(m) = timed.stage.model_transform else {
            continue;
        };
        if m.subchunk >= MODEL_TRANSFORM_SUBCHUNK_SLOTS {
            continue;
        }
        let entry = (
            m.subchunk,
            timed.stage.kind,
            Vec3::from_array(m.final_value),
        );
        match out
            .iter_mut()
            .find(|(s, k, _)| *s == entry.0 && *k == entry.1)
        {
            Some(existing) => existing.2 = entry.2,
            None => out.push(entry),
        }
    }
    out
}

pub fn apply_zone_door_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_npc: Query<&ZoneDoorNpc>,
    mut doors: ResMut<ZoneDoors>,
) {
    for ev in events.read() {
        let Some(m) = ev.stage.stage.model_transform else {
            continue;
        };
        // Retail stores four subchunks per group and draws only those, so a stage
        // addressing a fifth reaches nothing.
        if m.subchunk >= MODEL_TRANSFORM_SUBCHUNK_SLOTS {
            continue;
        }
        let Ok(npc) = q_npc.get(ev.actor) else {
            continue;
        };
        doors
            .leaves
            .entry((npc.four_cc, m.subchunk))
            .or_default()
            .start(
                ev.stage.stage.kind,
                Vec3::from_array(m.final_value),
                ev.stage.stage.duration_u32() as f32,
            );
    }
}

/// Advances the live tweens on the routine clock, then poses every leaf that is
/// currently spawned.
///
/// The pose lives in the resource rather than on the leaf entity because MMB
/// placements stream by distance: a door opened out of streaming range has no
/// leaf entity to hold state, and must still spawn open when the player walks up.
pub fn animate_zone_door_leaves(
    time: Res<Time>,
    mut doors: ResMut<ZoneDoors>,
    mut q: Query<(&ZoneDoorMesh, &mut Transform)>,
) {
    if doors.leaves.values().any(LeafMotion::animating) {
        let frames = time.delta_secs() * ROUTINE_FPS;
        for motion in doors.leaves.values_mut() {
            motion.advance(frames);
        }
    }
    for (mesh, mut transform) in &mut q {
        let posed = doors.leaf_pose(&mesh.0).local_transform();
        if *transform != posed {
            *transform = posed;
        }
    }
}

/// Writes the weather table that a routine's weather table stage selects. Only the door routines
/// named `Weather` ship the stage, in zones 58, 59 and 73-77.
pub fn apply_weather_table_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut table: ResMut<WeatherTableSelection>,
) {
    for ev in events.read() {
        if let StageKind::WeatherTable { suffixed, blend } = ev.stage.stage.kind {
            *table = WeatherTableSelection {
                suffixed,
                blend_secs: blend.minutes() * REAL_SECS_PER_VANA_MINUTE,
            };
        }
    }
}

pub struct ZoneDoorsPlugin;

impl Plugin for ZoneDoorsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneDoors>()
            .init_resource::<WeatherTableSelection>()
            .add_systems(
                Update,
                apply_weather_table_stages
                    .after(kuluu_render_effects::scheduler_runtime::tick_active_schedulers)
                    .after(reset_weather_table),
            )
            .add_message::<MogHouseExitChosen>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    sync_zone_door_dirs,
                    run_mog_house_door_routine
                        .before(kuluu_render_effects::scheduler_runtime::tick_active_schedulers),
                    trigger_event_doors,
                    trigger_server_door_routines,
                    event_routine::trigger_event_door_routines,
                    trigger_zone_doors
                        .before(kuluu_render_effects::scheduler_runtime::tick_active_schedulers),
                    apply_zone_door_stages
                        .after(kuluu_render_effects::scheduler_runtime::tick_active_schedulers),
                    animate_zone_door_leaves,
                )
                    .chain(),
            )
            .add_systems(Update, anchor_mog_house_door_cursor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::mzb::MmbPlacement;
    use ffxi_dat::scheduler::{ModelTransform, Scheduler, SchedulerStage, TimedStage};
    use kuluu_render_gfx::dat_mzb::placement_bevy_transform;

    mod event_door_routine;
    mod weather_door;

    const SSANDY_ZONE_DAT: u32 = 330;
    const SSANDY_STABLES_DOOR: [u8; 4] = *b"_6ey";
    // `/t_sa/door/_6ey/open` stores 1.3962256 rad; the exact 80 deg would be
    // 1.3962634. Nothing downstream may hardcode the angle — this bound only
    // pins that the DAT still says "about 80 degrees".
    const SSANDY_STABLES_SWING_DEG: f32 = 80.0;
    const SWING_DEG_TOLERANCE: f32 = 0.01;

    fn placement(block_id: &[u8; 4], rot_y: f32, scale_z: f32) -> MmbPlacement {
        MmbPlacement {
            id: [0; 16],
            trans: [0.0; 3],
            rot: [0.0, rot_y, 0.0],
            scale: [1.0, 1.0, scale_z],
            block_id: u32::from_le_bytes(*block_id),
            lod_near: 0.0,
            lod_mid: 0.0,
            lod_far: 0.0,
            special_effects: 0,
            area_resource_id: 0,
            sub_area_link: 0,
            light_references: [0; mzb::LIGHT_REFERENCE_COUNT],
        }
    }

    fn rotation_stage(subchunk: u32, y: f32, delay: u16, duration: u16) -> TimedStage {
        TimedStage {
            frame: 0,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind: StageKind::ModelRotation,
                raw_type: 0x0D,
                delay_frames: delay as i16,
                duration_frames: duration as i16,
                id: [0; 4],
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: Some(ModelTransform {
                    final_value: [0.0, y, 0.0],
                    subchunk,
                }),
                follow_points: None,
                screen_color: None,
                afterimage: None,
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
                random_group: None,
                sound_range: None,
                control_flow: None,
                actor_rotation: None,
                animation_mode: None,
                hand: None,
                turn_toward_step_degrees: None,
                overlay: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
                routine_call: 0,
            },
        }
    }

    fn door_entity(id: u32, animation: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 7,
            kind: kuluu_snapshot::EntityKind::Other,
            name: None,
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(EntityLook::Door {
                size: 2,
                door_id: Some(SSANDY_STABLES_DOOR),
            }),
            animation,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    // A door's own `open`, in the shape the DAT ships it: one stage per leaf,
    // the second delayed behind the first, both swinging over the same 70 frames.
    fn swing_dir(swing: f32) -> DoorDir {
        DoorDir::from_routines(
            DoorKind::Swing,
            SSANDY_STABLES_DOOR,
            vec![
                Scheduler {
                    name: SWING_ROUTINES.open,
                    stages: vec![
                        rotation_stage(0, swing, 0, SWING_FRAMES),
                        rotation_stage(1, swing, SWING_FRAMES, SWING_FRAMES),
                    ],
                },
                Scheduler {
                    name: SWING_ROUTINES.close,
                    stages: vec![
                        rotation_stage(0, 0.0, 0, SWING_FRAMES),
                        rotation_stage(1, 0.0, SWING_FRAMES, SWING_FRAMES),
                    ],
                },
            ],
        )
    }

    /// A stage of `kind` naming `id`, authored in the directory `local_dir`.
    fn named_stage(frame: u32, kind: StageKind, id: [u8; 4], local_dir: [u8; 4]) -> TimedStage {
        let mut timed = rotation_stage(0, 0.0, 0, 0);
        timed.frame = frame;
        timed.stage.kind = kind;
        timed.stage.id = id;
        timed.stage.local_dir = local_dir;
        timed.stage.model_transform = None;
        timed
    }

    const LAMP: [u8; 4] = *b"_l00";
    const LAMP_LOOP: [u8; 4] = *b"lton";
    const LAMP_GLOW: [u8; 4] = *b"RR09";
    const LAMP_PERIOD_FRAMES: u32 = 60;

    // The street lamp layout of zone DAT 345, reduced to its routines: `ligh/evst` starts
    // the sibling `lt08/lton` as a loop, `ligh/eved` stops it, and each `lton` pass starts one
    // generator.
    fn lamp_dir() -> DoorDir {
        let ligh = *b"ligh";
        let lt08 = *b"lt08";
        let mut assets = ActionAssets::default();
        let tree = &mut assets.routine_tree;
        tree.push(
            vec![LAMP, lt08],
            Scheduler {
                name: LAMP_LOOP,
                stages: vec![
                    named_stage(0, StageKind::Particle, LAMP_GLOW, lt08),
                    named_stage(LAMP_PERIOD_FRAMES, StageKind::Unknown, [0; 4], lt08),
                ],
            },
        );
        tree.push(
            vec![LAMP, ligh],
            Scheduler {
                name: PROP_ROUTINES.open,
                stages: vec![named_stage(
                    0,
                    StageKind::StartLoopingRoutine,
                    LAMP_LOOP,
                    ligh,
                )],
            },
        );
        tree.push(
            vec![LAMP, ligh],
            Scheduler {
                name: PROP_ROUTINES.close,
                stages: vec![named_stage(0, StageKind::StopRoutine, LAMP_LOOP, ligh)],
            },
        );
        DoorDir {
            kind: DoorKind::Prop,
            root: LAMP,
            order: 0,
            assets: Arc::new(assets),
        }
    }

    const SWING_FRAMES: u16 = 70;
    const DOOR_ENTITY_ID: u32 = 0x1701234;

    fn step(app: &mut App, frames: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(frames / ROUTINE_FPS));
        app.update();
    }

    fn see(app: &mut App, animation: u8) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![door_entity(DOOR_ENTITY_ID, animation)];
        step(app, 0.0);
    }

    /// How far the leaf has swung, as the distance its local +X corner has
    /// travelled from the shut pose. Measured on the matrix rather than on a
    /// decomposed yaw because the FFXI->Bevy flip is baked into it.
    fn swept(app: &App, leaf: Entity, rest: Mat4) -> f32 {
        let m = app
            .world()
            .entity(leaf)
            .get::<GlobalTransform>()
            .unwrap()
            .to_matrix();
        m.transform_point3(Vec3::X)
            .distance(rest.transform_point3(Vec3::X))
    }

    /// The whole join, driven through the registered systems: an animation-byte
    /// change on a door NPC has to reach the Transform of the MMB placements its
    /// FourCC names.
    #[test]
    fn an_animation_byte_change_swings_the_tagged_leaves() {
        let swing = SSANDY_STABLES_SWING_DEG.to_radians();
        let mut app = App::new();
        app.add_plugins(bevy::transform::TransformPlugin)
            .init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<ZoneDoors>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<kuluu_render_effects::scheduler_runtime::CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    trigger_zone_doors,
                    kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                    apply_zone_door_stages,
                    animate_zone_door_leaves,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<ZoneDoors>()
            .dirs
            .insert(u32::from_le_bytes(SSANDY_STABLES_DOOR), swing_dir(swing));

        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        let shut: Vec<Mat4> = (0..2)
            .map(|slot| {
                ZoneDoorLeaf::new(slot, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0))
                    .posed_transform(DoorPose::default())
            })
            .collect();
        let open_swing = ZoneDoorLeaf::new(0, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0))
            .posed_transform(DoorPose {
                rotation: Vec3::new(0.0, swing, 0.0),
                ..Default::default()
            })
            .transform_point3(Vec3::X)
            .distance(shut[0].transform_point3(Vec3::X));
        let leaves: Vec<Entity> = (0..2)
            .map(|slot| {
                let leaf = ZoneDoorLeaf::new(slot, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0));
                let parent = app
                    .world_mut()
                    .spawn((leaf, Transform::from_matrix(shut[slot as usize])))
                    .id();
                app.world_mut()
                    .spawn((ZoneDoorMesh(leaf), Transform::default(), ChildOf(parent)))
                    .id()
            })
            .collect();

        see(&mut app, animation::CLOSE_DOOR);
        assert_eq!(swept(&app, leaves[0], shut[0]), 0.0, "arrives shut");

        // The routine is inserted through Commands and its frame-0 stages are read
        // back by the two consumers after it, so the swing is live on the frame
        // the byte changed.
        see(&mut app, animation::OPEN_DOOR);
        step(&mut app, SWING_FRAMES as f32 / 2.0);
        for (slot, leaf) in leaves.iter().enumerate() {
            let half = swept(&app, *leaf, shut[slot]);
            assert!(
                half > 0.0 && half < open_swing,
                "leaf {slot} is mid-swing half way through the stage, got {half} of {open_swing}"
            );
        }

        step(&mut app, SWING_FRAMES as f32 / 2.0);
        for (slot, leaf) in leaves.iter().enumerate() {
            assert!(
                (swept(&app, *leaf, shut[slot]) - open_swing).abs() < 1e-4,
                "both leaves end fully open — leaf 1's delay gates the stages after \
                 it, not itself"
            );
        }

        see(&mut app, animation::CLOSE_DOOR);
        step(&mut app, SWING_FRAMES as f32);
        for (slot, leaf) in leaves.iter().enumerate() {
            assert!(
                swept(&app, *leaf, shut[slot]) < 1e-4,
                "closing returns leaf {slot} to the authored placement pose"
            );
        }
    }

    #[derive(Resource, Default)]
    struct GlowStarts(u32);

    fn count_glow_starts(
        mut events: MessageReader<SchedulerStageEvent>,
        mut starts: ResMut<GlowStarts>,
    ) {
        starts.0 += events
            .read()
            .filter(|ev| ev.stage.stage.kind == StageKind::Particle)
            .filter(|ev| ev.stage.stage.id == LAMP_GLOW)
            .count() as u32;
    }

    /// Animation 8 runs the prop's `evst`, whose stage 0x73 starts `lton` as a loop that
    /// restarts each period. Animation 9 runs `eved`, whose stage 0x5F stops it
    /// (docs/door-type-lamp-light-routines-static-research-20261205.md rules 3, 4 and 6).
    #[test]
    fn a_lamp_lights_on_8_and_goes_dark_on_9() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<ZoneDoors>()
            .init_resource::<GlowStarts>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<kuluu_render_effects::scheduler_runtime::CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    trigger_zone_doors,
                    kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                    kuluu_render_effects::scheduler_runtime::dispatch_routine_control_stages,
                    count_glow_starts,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<ZoneDoors>()
            .dirs
            .insert(u32::from_le_bytes(LAMP), lamp_dir());
        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        let see_lamp = |app: &mut App, animation: u8| {
            let mut lamp = door_entity(DOOR_ENTITY_ID, animation);
            lamp.look = Some(EntityLook::Door {
                size: 2,
                door_id: Some(LAMP),
            });
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = vec![lamp];
            step(app, 0.0);
        };
        let looping = |app: &App| {
            app.world()
                .get::<ActiveSchedulers>(npc)
                .is_some_and(|s| s.routine_names().any(|name| name == LAMP_LOOP))
        };

        see_lamp(&mut app, animation::CLOSE_DOOR);
        step(&mut app, 1.0);
        assert!(!looping(&app), "a lamp that arrives with 9 stays dark");
        assert_eq!(app.world().resource::<GlowStarts>().0, 0);

        see_lamp(&mut app, animation::OPEN_DOOR);
        step(&mut app, 1.0);
        assert!(looping(&app), "8 starts the lamp loop");
        let passes = 3;
        for _ in 0..passes * LAMP_PERIOD_FRAMES {
            step(&mut app, 1.0);
        }
        assert!(looping(&app), "the loop outlives its 60-frame length");
        let starts = app.world().resource::<GlowStarts>().0;
        assert!(
            (passes..=passes + 1).contains(&starts),
            "each pass starts the glow once: {starts} starts over {passes} periods"
        );

        see_lamp(&mut app, animation::CLOSE_DOOR);
        step(&mut app, 1.0);
        assert!(!looping(&app), "9 stops the lamp loop");
        for _ in 0..2 * LAMP_PERIOD_FRAMES {
            step(&mut app, 1.0);
        }
        assert_eq!(
            app.world().resource::<GlowStarts>().0,
            starts,
            "a stopped lamp starts no more glow"
        );
    }

    /// The 0x4C/0x4D/0x4F StatusEvent writes on the Mount cue swing the door
    /// the target's look names, with the server's byte still shut: the event is
    /// the only trigger. A repeated cue and a non-door status swing nothing
    /// (research/XiEvents/OpCodes/0x004C.md, 0x004D.md, 0x004F.md).
    #[test]
    fn an_event_cue_swings_the_door_and_dedups_on_the_same_state() {
        event_cue_swings_once(animation::OPEN_DOOR);
    }

    /// The second open status of 0x8E swings the door as 8 does.
    #[test]
    fn the_second_open_status_swings_the_door() {
        event_cue_swings_once(45);
    }

    fn event_cue_swings_once(open_status: u8) {
        let swing = SSANDY_STABLES_SWING_DEG.to_radians();
        let mut app = App::new();
        app.add_plugins(bevy::transform::TransformPlugin)
            .init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<ZoneDoors>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<kuluu_render_effects::scheduler_runtime::CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    trigger_event_doors,
                    trigger_zone_doors,
                    kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                    apply_zone_door_stages,
                    animate_zone_door_leaves,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<ZoneDoors>()
            .dirs
            .insert(u32::from_le_bytes(SSANDY_STABLES_DOOR), swing_dir(swing));

        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        let shut: Vec<Mat4> = (0..2)
            .map(|slot| {
                ZoneDoorLeaf::new(slot, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0))
                    .posed_transform(DoorPose::default())
            })
            .collect();
        let leaves: Vec<Entity> = (0..2)
            .map(|slot| {
                let leaf = ZoneDoorLeaf::new(slot, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0));
                let parent = app
                    .world_mut()
                    .spawn((leaf, Transform::from_matrix(shut[slot as usize])))
                    .id();
                app.world_mut()
                    .spawn((ZoneDoorMesh(leaf), Transform::default(), ChildOf(parent)))
                    .id()
            })
            .collect();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![door_entity(DOOR_ENTITY_ID, animation::CLOSE_DOOR)];

        let push_cue = |app: &mut App, cue: kuluu_snapshot::CutsceneCue| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        let open_cue = kuluu_snapshot::CutsceneCue::Mount {
            target: kuluu_snapshot::CutsceneActor::Entity {
                server_id: DOOR_ENTITY_ID,
            },
            status_event: open_status,
            mount_id: None,
        };

        push_cue(&mut app, open_cue);
        step(&mut app, SWING_FRAMES as f32 / 2.0);
        for (slot, leaf) in leaves.iter().enumerate() {
            assert!(
                swept(&app, *leaf, shut[slot]) > 0.0,
                "leaf {slot} swings on the event cue, the server byte still shut"
            );
        }
        step(&mut app, SWING_FRAMES as f32 / 2.0);

        let at = (0..2)
            .map(|slot| swept(&app, leaves[slot], shut[slot]))
            .collect::<Vec<_>>();
        push_cue(&mut app, open_cue);
        step(&mut app, 1.0);
        for (slot, leaf) in leaves.iter().enumerate() {
            assert_eq!(
                swept(&app, *leaf, shut[slot]),
                at[slot],
                "leaf {slot} does not re-swing on the same state"
            );
        }

        for status in [animation::CHOCOBO, open_status] {
            let before = (0..2)
                .map(|slot| swept(&app, leaves[slot], shut[slot]))
                .collect::<Vec<_>>();
            push_cue(
                &mut app,
                kuluu_snapshot::CutsceneCue::Mount {
                    target: kuluu_snapshot::CutsceneActor::Entity {
                        server_id: DOOR_ENTITY_ID,
                    },
                    status_event: status,
                    mount_id: (status == animation::CHOCOBO).then_some(1),
                },
            );
            step(&mut app, 1.0);
            for (slot, leaf) in leaves.iter().enumerate() {
                assert_eq!(
                    swept(&app, *leaf, shut[slot]),
                    before[slot],
                    "status {status} swings nothing"
                );
            }
        }
    }

    /// An app that runs the two door systems on one shut door, and that door's entity.
    fn event_door_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<ZoneDoors>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_systems(Update, (trigger_event_doors, trigger_zone_doors).chain());
        app.world_mut().resource_mut::<ZoneDoors>().dirs.insert(
            u32::from_le_bytes(SSANDY_STABLES_DOOR),
            swing_dir(SSANDY_STABLES_SWING_DEG.to_radians()),
        );
        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        wire(&mut app, animation::CLOSE_DOOR);
        (app, npc)
    }

    fn wire(app: &mut App, animation: u8) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![door_entity(DOOR_ENTITY_ID, animation)];
        app.update();
    }

    fn log(app: &mut App, event: kuluu_snapshot::ViewerEvent) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(event);
        app.update();
    }

    fn event_status(status_event: u8) -> kuluu_snapshot::ViewerEvent {
        kuluu_snapshot::ViewerEvent::Cutscene {
            cue: kuluu_snapshot::CutsceneCue::Mount {
                target: kuluu_snapshot::CutsceneActor::Entity {
                    server_id: DOOR_ENTITY_ID,
                },
                status_event,
                mount_id: None,
            },
        }
    }

    fn routines_run(app: &App, npc: Entity) -> usize {
        app.world()
            .get::<ActiveSchedulers>(npc)
            .map_or(0, |scheds| scheds.routine_names().count())
    }

    /// Port Bastok event 141 writes 8 and never 9, and the wire byte stays 9.
    #[test]
    fn an_event_end_closes_a_door_that_the_event_opened() {
        let (mut app, npc) = event_door_app();
        log(&mut app, event_status(animation::OPEN_DOOR));
        assert_eq!(routines_run(&app, npc), 1, "the open routine");
        log(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        assert_eq!(routines_run(&app, npc), 2, "one close routine");
        app.update();
        assert_eq!(routines_run(&app, npc), 2);
    }

    #[test]
    fn an_event_end_runs_nothing_for_a_door_that_the_event_closed() {
        let (mut app, npc) = event_door_app();
        log(&mut app, event_status(animation::OPEN_DOOR));
        log(&mut app, event_status(animation::CLOSE_DOOR));
        let run = routines_run(&app, npc);
        log(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        assert_eq!(routines_run(&app, npc), run);
    }

    #[test]
    fn a_wire_change_during_an_event_waits_for_the_event_end() {
        let (mut app, npc) = event_door_app();
        log(&mut app, event_status(animation::OPEN_DOOR));
        wire(&mut app, animation::OPEN_DOOR);
        wire(&mut app, animation::CLOSE_DOOR);
        assert_eq!(routines_run(&app, npc), 1);
        log(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        assert_eq!(routines_run(&app, npc), 2);
    }

    #[test]
    fn a_zone_change_drops_the_event_status_without_a_routine() {
        let (mut app, npc) = event_door_app();
        log(&mut app, event_status(animation::OPEN_DOOR));
        log(
            &mut app,
            kuluu_snapshot::ViewerEvent::Disconnected {
                reason: String::new(),
            },
        );
        assert_eq!(routines_run(&app, npc), 1);
        assert_eq!(
            app.world().get::<ZoneDoorNpc>(npc).unwrap().event_animation,
            None
        );
    }

    fn door_kept(status: u8) -> kuluu_snapshot::ViewerEvent {
        kuluu_snapshot::ViewerEvent::Cutscene {
            cue: kuluu_snapshot::CutsceneCue::DoorStatusKept {
                actor: kuluu_snapshot::CutsceneActor::Entity {
                    server_id: DOOR_ENTITY_ID,
                },
                status,
            },
        }
    }

    /// An event opens the door, keeps it and ends. The snapshot still carries the shut byte.
    fn kept_open_after_the_event() -> (App, Entity) {
        let (mut app, npc) = event_door_app();
        log(&mut app, event_status(animation::OPEN_DOOR));
        log(&mut app, door_kept(animation::OPEN_DOOR));
        log(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        (app, npc)
    }

    /// The Mog Garden event 1012 furrow doors stay open after the event
    /// (docs/mog-garden-event-end-actor-budget-implement-084c-w370-20261225.json,
    /// `rule_b_door_status`). The event end can reach the viewer before the snapshot does.
    #[test]
    fn a_kept_door_stays_open_after_the_event_end() {
        let (mut app, npc) = kept_open_after_the_event();
        assert_eq!(routines_run(&app, npc), 1, "only the open routine");
        wire(&mut app, animation::OPEN_DOOR);
        assert_eq!(routines_run(&app, npc), 1);
    }

    #[test]
    fn a_later_server_status_replaces_the_kept_one() {
        let (mut app, npc) = kept_open_after_the_event();
        wire(&mut app, animation::OPEN_DOOR);
        wire(&mut app, animation::CLOSE_DOOR);
        assert_eq!(routines_run(&app, npc), 2, "the close routine");
    }

    #[test]
    fn a_zone_change_clears_the_kept_status() {
        let (mut app, npc) = kept_open_after_the_event();
        log(
            &mut app,
            kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: None,
                to: 230,
            },
        );
        assert_eq!(
            app.world().get::<ZoneDoorNpc>(npc).unwrap().kept_status,
            None
        );
        assert_eq!(routines_run(&app, npc), 1);
    }

    #[test]
    fn the_status_table_opens_and_closes_on_change() {
        let dir = swing_dir(SSANDY_STABLES_SWING_DEG.to_radians());
        for status in [26, 29] {
            assert_eq!(dir.routine_for(status, false), Some(SWING_ROUTINES.open));
        }
        for status in [27, 30, 46] {
            assert_eq!(dir.routine_for(status, false), Some(SWING_ROUTINES.close));
        }
    }

    #[test]
    fn wire_door_id_and_placement_block_id_are_the_same_key() {
        let leaf = ZoneDoorLeaf::new(0, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0));
        let from_wire = DoorId::new(SSANDY_STABLES_DOOR).expect("printable FourCC");
        assert_eq!(leaf.four_cc, from_wire.block_id());
        assert_eq!(leaf.four_cc.to_le_bytes(), SSANDY_STABLES_DOOR);
    }

    #[test]
    fn leaf_slots_number_group_members_in_placement_order() {
        let placements = [
            placement(b"door", 0.0, 1.0),
            placement(&SSANDY_STABLES_DOOR, 0.0, 1.0),
            placement(b"_zzz", 0.0, 1.0),
            placement(&SSANDY_STABLES_DOOR, 0.0, -1.0),
        ];
        let slots = leaf_slots(&placements);
        assert_eq!(slots.get(&1), Some(&0));
        assert_eq!(slots.get(&3), Some(&1));
        assert_eq!(slots.get(&2), Some(&0), "each FourCC numbers from 0");
        assert_eq!(slots.get(&0), None, "no leading _/@ is not a group");
    }

    #[test]
    fn rest_pose_reproduces_the_placement_transform() {
        let p = placement(&SSANDY_STABLES_DOOR, std::f32::consts::FRAC_PI_2, -1.0);
        let leaf = ZoneDoorLeaf::new(1, &p);
        assert_eq!(
            leaf.posed_transform(DoorPose::default()),
            placement_bevy_transform(
                Vec3::from_array(p.scale),
                Vec3::from_array(p.rot),
                Vec3::from_array(p.trans),
            ),
            "a closed door must render exactly where the un-posed placement did"
        );
    }

    #[test]
    fn pose_offsets_the_authored_rotation_rather_than_replacing_it() {
        let authored = std::f32::consts::FRAC_PI_2;
        let swing = SSANDY_STABLES_SWING_DEG.to_radians();
        let leaf = ZoneDoorLeaf::new(0, &placement(&SSANDY_STABLES_DOOR, authored, 1.0));
        let open = leaf.posed_transform(DoorPose {
            rotation: Vec3::new(0.0, swing, 0.0),
            ..Default::default()
        });
        let expected =
            placement_bevy_transform(Vec3::ONE, Vec3::new(0.0, authored + swing, 0.0), Vec3::ZERO);
        assert!(
            (open - expected)
                .to_cols_array()
                .iter()
                .all(|v| v.abs() < 1e-5),
            "open pose is authored + swing, not swing alone"
        );
    }

    #[test]
    fn mirrored_pair_free_edges_open_to_the_same_side() {
        let swing = SSANDY_STABLES_SWING_DEG.to_radians();
        for mirror in [Vec3::new(-1.0, 1.0, 1.0), Vec3::new(1.0, 1.0, -1.0)] {
            for angle in [swing, -swing] {
                let pose = DoorPose {
                    rotation: Vec3::Y * angle,
                    ..Default::default()
                };
                let plain = ZoneDoorLeaf::new(0, &placement(&SSANDY_STABLES_DOOR, 0.0, 1.0));
                let mut mirrored_placement = placement(&SSANDY_STABLES_DOOR, 0.0, 1.0);
                mirrored_placement.scale = mirror.to_array();
                let mirrored = ZoneDoorLeaf::new(1, &mirrored_placement);
                let plain_edge = plain
                    .posed_transform(DoorPose::default())
                    .inverse()
                    .transform_vector3(Vec3::X);
                let mirrored_edge = mirrored
                    .posed_transform(DoorPose::default())
                    .inverse()
                    .transform_vector3(-Vec3::X);
                let plain_push = plain.posed_transform(pose).transform_vector3(plain_edge).z;
                let mirrored_push = mirrored
                    .posed_transform(pose)
                    .transform_vector3(mirrored_edge)
                    .z;
                assert!(
                    plain_push * mirrored_push > 0.0,
                    "mirror={mirror:?}, angle={angle}, pushes={plain_push},{mirrored_push}"
                );
            }
        }
    }

    #[test]
    fn mesh_hierarchy_preserves_nonuniform_mirrored_affine_and_cleanup() {
        const NONUNIFORM_SCALE: Vec3 = Vec3::new(-0.89, 0.82, 1.0);
        const MATRIX_TOLERANCE: f32 = 1e-5;
        let mut p = placement(&SSANDY_STABLES_DOOR, std::f32::consts::FRAC_PI_4, 1.0);
        p.scale = NONUNIFORM_SCALE.to_array();
        let leaf = ZoneDoorLeaf::new(0, &p);
        let mut app = App::new();
        app.add_plugins(bevy::transform::TransformPlugin)
            .init_resource::<Time>()
            .init_resource::<ZoneDoors>()
            .add_systems(Update, animate_zone_door_leaves);
        app.world_mut()
            .resource_mut::<ZoneDoors>()
            .leaves
            .entry(leaf.key())
            .or_default()
            .snap(
                StageKind::ModelRotation,
                Vec3::Y * std::f32::consts::FRAC_PI_4,
            );
        let parent = app
            .world_mut()
            .spawn((
                leaf,
                Transform::from_matrix(leaf.posed_transform(DoorPose::default())),
            ))
            .id();
        let mesh = app
            .world_mut()
            .spawn((ZoneDoorMesh(leaf), Transform::default(), ChildOf(parent)))
            .id();
        app.update();
        let actual = app
            .world()
            .get::<GlobalTransform>(mesh)
            .unwrap()
            .to_matrix();
        let pose = app.world().resource::<ZoneDoors>().leaf_pose(&leaf);
        let expected = leaf.posed_transform(pose);
        assert!((actual - expected)
            .to_cols_array()
            .iter()
            .all(|v| v.abs() < MATRIX_TOLERANCE));
        let flattened = Transform::from_matrix(expected).to_matrix();
        assert!((flattened - expected)
            .to_cols_array()
            .iter()
            .any(|v| v.abs() > MATRIX_TOLERANCE));
        app.world_mut().entity_mut(parent).despawn();
        assert!(app.world().get_entity(mesh).is_err());
    }

    #[test]
    fn platform_world_height_survives_local_translation_composition() {
        const PLATFORM_HEIGHT: f32 = 7.0;
        const WORLD_OFFSET: Vec3 = Vec3::new(3.0, 4.0, 5.0);
        const HEIGHT_TOLERANCE: f32 = 1e-5;
        let mut p = placement(&SSANDY_STABLES_DOOR, std::f32::consts::FRAC_PI_4, -1.0);
        p.scale[1] = 2.0;
        p.rot[0] = std::f32::consts::FRAC_PI_4;
        let leaf = ZoneDoorLeaf::new(0, &p).with_world_offset(WORLD_OFFSET);
        let mut doors = ZoneDoors::default();
        doors.set_platform_height(leaf.four_cc, PLATFORM_HEIGHT);
        let actual = leaf
            .posed_transform(doors.leaf_pose(&leaf))
            .transform_point3(Vec3::ZERO);
        assert!((actual.y - (WORLD_OFFSET.y - PLATFORM_HEIGHT)).abs() < HEIGHT_TOLERANCE);
        doors.clear_platform_height(leaf.four_cc);
        assert_eq!(doors.leaf_pose(&leaf), DoorPose::default());
    }

    #[test]
    fn rotation_interpolates_over_the_stage_duration() {
        const DURATION: f32 = 70.0;
        let swing = SSANDY_STABLES_SWING_DEG.to_radians();
        let mut motion = LeafMotion::default();
        motion.start(
            StageKind::ModelRotation,
            Vec3::new(0.0, swing, 0.0),
            DURATION,
        );
        assert_eq!(motion.pose.rotation, Vec3::ZERO, "frame 0 is the rest pose");

        motion.advance(DURATION / 2.0);
        assert!((motion.pose.rotation.y - swing / 2.0).abs() < 1e-5);
        assert!(motion.animating());

        motion.advance(DURATION / 2.0);
        assert!((motion.pose.rotation.y - swing).abs() < 1e-5);
        assert!(!motion.animating(), "the tween ends with the stage");

        motion.advance(DURATION);
        assert!(
            (motion.pose.rotation.y - swing).abs() < 1e-5,
            "an ended stage holds its final value"
        );
    }

    #[test]
    fn a_stage_resumes_from_wherever_the_leaf_is() {
        const DURATION: f32 = 70.0;
        let swing = SSANDY_STABLES_SWING_DEG.to_radians();
        let mut motion = LeafMotion::default();
        motion.start(
            StageKind::ModelRotation,
            Vec3::new(0.0, swing, 0.0),
            DURATION,
        );
        motion.advance(DURATION / 2.0);

        motion.start(StageKind::ModelRotation, Vec3::ZERO, DURATION);
        assert!((motion.pose.rotation.y - swing / 2.0).abs() < 1e-5);
        motion.advance(DURATION / 2.0);
        assert!((motion.pose.rotation.y - swing / 4.0).abs() < 1e-5);
    }

    #[test]
    fn a_zero_duration_stage_snaps() {
        let mut motion = LeafMotion::default();
        motion.start(StageKind::ModelTranslation, Vec3::new(0.0, 10.0, 0.0), 0.0);
        assert_eq!(motion.pose.translation, Vec3::new(0.0, 10.0, 0.0));
        assert!(!motion.animating());
    }

    #[test]
    fn rotation_and_translation_stages_do_not_share_a_track() {
        let mut motion = LeafMotion::default();
        motion.snap(StageKind::ModelRotation, Vec3::new(0.0, 1.0, 0.0));
        motion.snap(StageKind::ModelTranslation, Vec3::new(0.0, 3.0, 0.0));
        assert_eq!(motion.pose.rotation, Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(motion.pose.translation, Vec3::new(0.0, 3.0, 0.0));
    }

    #[test]
    fn later_stages_win_the_on_arrival_pose() {
        let dir = DoorDir::from_routines(
            DoorKind::Swing,
            SSANDY_STABLES_DOOR,
            vec![Scheduler {
                name: SWING_ROUTINES.open,
                stages: vec![
                    rotation_stage(0, 0.5, 0, 60),
                    rotation_stage(0, 1.25, 0, 60),
                    rotation_stage(1, 0.75, 0, 60),
                ],
            }],
        );
        let finals = final_offsets(&dir, &SWING_ROUTINES.open);
        assert_eq!(finals.len(), 2);
        assert_eq!(
            finals[0],
            (0, StageKind::ModelRotation, Vec3::new(0.0, 1.25, 0.0))
        );
        assert_eq!(
            finals[1],
            (1, StageKind::ModelRotation, Vec3::new(0.0, 0.75, 0.0))
        );
    }

    #[test]
    fn a_stage_past_the_fourth_slot_addresses_nothing() {
        let dir = DoorDir::from_routines(
            DoorKind::Swing,
            SSANDY_STABLES_DOOR,
            vec![Scheduler {
                name: SWING_ROUTINES.open,
                stages: vec![rotation_stage(MODEL_TRANSFORM_SUBCHUNK_SLOTS, 1.0, 0, 60)],
            }],
        );
        assert!(final_offsets(&dir, &SWING_ROUTINES.open).is_empty());
    }

    fn empty_routines(names: &[[u8; 4]]) -> Vec<Scheduler> {
        names
            .iter()
            .map(|name| Scheduler {
                name: *name,
                stages: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn the_animation_byte_picks_the_routine() {
        let (open, close) = (SWING_ROUTINES.open, SWING_ROUTINES.close);
        let animated = DoorDir::from_routines(
            DoorKind::Swing,
            SSANDY_STABLES_DOOR,
            empty_routines(&[open, close]),
        );
        assert_eq!(
            animated.routine_for(animation::OPEN_DOOR, false),
            Some(open)
        );
        assert_eq!(
            animated.routine_for(animation::CLOSE_DOOR, false),
            Some(close)
        );
        assert_eq!(
            animated.routine_for(animation::OPEN_DOOR, true),
            Some(open),
            "no on-arrival twin falls back to the animated routine"
        );
        assert_eq!(animated.routine_for(animation::NONE, false), None);
        assert_eq!(animated.routine_for(animation::ATTACK, false), None);
        assert_eq!(
            animated.routine_for(animation::ATTACK, true),
            Some(close),
            "an arrival on any byte that is not open-like takes the closed routine"
        );
        assert_eq!(animated.routine_for(45, false), Some(open));
        assert_eq!(animated.routine_for(29, true), Some(open));

        let with_twins = DoorDir::from_routines(
            DoorKind::Swing,
            SSANDY_STABLES_DOOR,
            empty_routines(&[open, close, SWING_ROUTINES.arrive_open]),
        );
        assert_eq!(
            with_twins.routine_for(animation::OPEN_DOOR, true),
            Some(SWING_ROUTINES.arrive_open)
        );
        assert_eq!(
            with_twins.routine_for(animation::OPEN_DOOR, false),
            Some(open),
            "a state change still swings"
        );

        let lamp = DoorDir::from_routines(
            DoorKind::Prop,
            LAMP,
            empty_routines(&[open, close, PROP_ROUTINES.open, PROP_ROUTINES.close]),
        );
        assert_eq!(
            lamp.routine_for(animation::OPEN_DOOR, false),
            Some(PROP_ROUTINES.open),
            "a prop ignores swing routines"
        );
        assert_eq!(
            lamp.routine_for(animation::CLOSE_DOOR, true),
            Some(PROP_ROUTINES.close)
        );
    }

    #[test]
    fn resting_a_group_leaves_the_other_doors_alone() {
        let stables = u32::from_le_bytes(SSANDY_STABLES_DOOR);
        let other = u32::from_le_bytes(*b"_6e1");
        let mut doors = ZoneDoors::default();
        for key in [(stables, 0), (stables, 1), (other, 0)] {
            doors
                .leaves
                .entry(key)
                .or_default()
                .snap(StageKind::ModelRotation, Vec3::new(0.0, 1.4, 0.0));
        }
        doors.rest_group(stables);
        assert_eq!(doors.pose((stables, 0)), DoorPose::default());
        assert_eq!(doors.pose((stables, 1)), DoorPose::default());
        assert_eq!(doors.pose((other, 0)).rotation.y, 1.4);
    }

    #[test]
    fn a_door_look_without_a_four_cc_joins_nothing() {
        assert_eq!(
            door_four_cc(Some(&EntityLook::Door {
                size: 2,
                door_id: Some(SSANDY_STABLES_DOOR),
            })),
            Some(u32::from_le_bytes(SSANDY_STABLES_DOOR))
        );
        assert_eq!(
            door_four_cc(Some(&EntityLook::Door {
                size: 2,
                door_id: None,
            })),
            None
        );
        assert_eq!(
            door_four_cc(Some(&EntityLook::Transport {
                size: 3,
                model_id: None,
                animation_start: None,
                travel_secs: None,
            })),
            None
        );
    }

    #[test]
    fn real_dat_southern_sandoria_stables_door_swings_both_leaves() {
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(SSANDY_ZONE_DAT) else {
            return;
        };
        let dirs = door_dirs(&bytes);
        let dir = dirs
            .get(&u32::from_le_bytes(SSANDY_STABLES_DOOR))
            .expect("_6ey is an animated door directory");
        assert_eq!(
            dir.kind,
            DoorKind::Swing,
            "_6ey keys an MZB placement group"
        );

        let open = final_offsets(dir, &SWING_ROUTINES.open);
        assert_eq!(open.len(), 2, "two leaves are addressed");
        for (slot, (subchunk, kind, value)) in open.iter().enumerate() {
            assert_eq!(*subchunk, slot as u32);
            assert_eq!(*kind, StageKind::ModelRotation);
            assert!(
                (value.y.to_degrees().abs() - SSANDY_STABLES_SWING_DEG).abs() < SWING_DEG_TOLERANCE,
                "leaf {slot} swings about Y by ~{SSANDY_STABLES_SWING_DEG} deg, got {value:?}"
            );
            assert_eq!(value.x, 0.0);
            assert_eq!(value.z, 0.0);
        }

        for (_, _, value) in final_offsets(dir, &SWING_ROUTINES.close) {
            assert_eq!(
                value,
                Vec3::ZERO,
                "closing returns to the authored placement pose"
            );
        }

        assert_eq!(
            dir.assets.seps.len(),
            2,
            "the open and close cues live in the dir"
        );
        let sounds: Vec<u32> = {
            let active = dir.active(&SWING_ROUTINES.open).unwrap();
            active
                .stages
                .iter()
                .filter(|t| t.stage.kind == StageKind::SoundOnTarget)
                .filter_map(|t| dir.assets.seps.get(&t.stage.id).map(|s| s.se_id))
                .collect()
        };
        assert_eq!(sounds.len(), 1, "opening plays one cue: {sounds:?}");
    }

    /// Zone 245 (Lower Jeuno) is DAT 345.
    const LOWER_JEUNO_ZONE_DAT: u32 = 345;

    /// Lower Jeuno's lamp `_l00` has no placement group, so it is a prop. Its nested
    /// `ligh/evst` and `ligh/eved` are its routines, and `evst` reaches the sibling
    /// `lt08/lton` with the generators and meshes of that directory
    /// (docs/door-type-lamp-light-routines-static-research-20261205.md).
    #[test]
    fn real_dat_lower_jeuno_lamp_registers_as_a_prop() {
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(LOWER_JEUNO_ZONE_DAT) else {
            return;
        };
        let dirs = door_dirs(&bytes);
        let lamp = dirs
            .get(&u32::from_le_bytes(LAMP))
            .expect("_l00 is a door directory");
        assert_eq!(lamp.kind, DoorKind::Prop);
        assert_eq!(
            lamp.routine_for(animation::OPEN_DOOR, false),
            Some(PROP_ROUTINES.open)
        );
        assert_eq!(
            lamp.routine_for(animation::CLOSE_DOOR, false),
            Some(PROP_ROUTINES.close)
        );
        assert_eq!(
            lamp.routine_for(animation::OPEN_DOOR, true),
            Some(PROP_ROUTINES.arrive_open)
        );
        assert_eq!(
            lamp.routine_for(animation::CLOSE_DOOR, true),
            Some(PROP_ROUTINES.arrive_close)
        );

        let evst = lamp.active(&PROP_ROUTINES.open).expect("evst flattens");
        let start = evst
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::StartLoopingRoutine)
            .expect("evst starts a loop");
        assert_eq!(start.stage.id, LAMP_LOOP);
        let tree = &lamp.assets.routine_tree;
        let from = tree
            .dir_of(&PROP_ROUTINES.open, start.stage.local_dir)
            .expect("evst's directory is in the tree");
        let lton = ActiveScheduler::from_tree(tree, from, &LAMP_LOOP).expect("lton resolves");
        let generators: Vec<_> = lton
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle)
            .map(|t| (t.stage.local_dir, t.stage.id))
            .collect();
        assert_eq!(generators.len(), 2, "lton starts the glass and the halo");
        for (dir, id) in generators {
            let def = lamp
                .assets
                .particle_def(dir, &id)
                .unwrap_or_else(|| panic!("{} is read", String::from_utf8_lossy(&id)));
            assert_eq!(
                def.attach_mode,
                ffxi_dat::particle_gen::attach_mode::UNATTACHED,
                "the lamp's generators sit at zone positions"
            );
        }
        assert!(
            lamp.assets.mmbs.contains_key(b"rnp2"),
            "the glass mesh is read"
        );

        let gate = dirs
            .get(&u32::from_le_bytes(*b"_6t1"))
            .expect("_6t1 is a door directory");
        assert_eq!(
            gate.kind,
            DoorKind::Swing,
            "_6t1 keys an MZB placement group"
        );
    }

    /// The tagging site: only `_`/`@` group members may carry a leaf tag.
    #[test]
    fn real_dat_zone_build_tags_exactly_the_group_members() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(Default::default);
        let build =
            kuluu_render_gfx::dat_mzb::build_zone_mmb_spawns(&root, SSANDY_ZONE_DAT, None, None)
                .expect("Southern San d'Oria builds");

        let stables = build
            .spawns
            .iter()
            .filter_map(|s| s.door)
            .filter(|d| d.four_cc == u32::from_le_bytes(SSANDY_STABLES_DOOR))
            .count();
        assert_eq!(stables, 2, "both stables leaves reach the renderer tagged");
        assert!(
            build
                .spawns
                .iter()
                .filter_map(|s| s.door)
                .all(|d| d.subchunk < MODEL_TRANSFORM_SUBCHUNK_SLOTS),
            "retail keeps four subchunks per group, so no leaf may be tagged past the fourth"
        );
    }

    #[test]
    fn real_dat_door_leaves_are_tagged_by_their_placement_group() {
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(SSANDY_ZONE_DAT) else {
            return;
        };
        let chunks: Vec<_> = ffxi_dat::walk(&bytes).filter_map(Result::ok).collect();
        let mzb_chunk = chunks
            .iter()
            .find(|c| c.kind == ffxi_dat::ChunkKind::Mzb as u8)
            .expect("zone DAT ships an MZB");
        let plain = mzb::decrypt(mzb_chunk.data).expect("decrypt");
        let header = mzb::MzbHeader::parse(&plain).expect("header");
        let placements = mzb::parse_mmb_placements(&plain, &header).expect("placements");

        let slots = leaf_slots(&placements);
        let leaves: Vec<ZoneDoorLeaf> = slots
            .iter()
            .map(|(idx, slot)| ZoneDoorLeaf::new(*slot, &placements[*idx]))
            .filter(|l| l.four_cc == u32::from_le_bytes(SSANDY_STABLES_DOOR))
            .collect();
        assert_eq!(leaves.len(), 2, "the stables door draws two leaves");

        let mut addressed: Vec<u32> = leaves.iter().map(|l| l.subchunk).collect();
        addressed.sort_unstable();
        assert_eq!(
            addressed,
            vec![0, 1],
            "the slots the open routine addresses are the slots the MZB group fills"
        );
        assert!(
            leaves.iter().any(|l| l.base_scale.z < 0.0),
            "the second leaf is the first mirrored"
        );
    }

    const PROMYVION_HOLLA_ZONE_DAT: u32 = 116;
    const STREAM: [u8; 4] = *b"_0g1";
    const STREAM_ROUTINES: [u8; 4] = *b"snwg";
    // The generators `snwg/wk0s` stops with stage 0x2D.
    const STREAM_STOPPED: [[u8; 4]; 4] = [*b"mar1", *b"krb1", *b"kra1", *b"mawa"];
    // The routines `snwg/lph1` starts with stage 0x73 and `snwg/wk0s` stops with stage 0x5F.
    const STREAM_LOOPS: [[u8; 4]; 5] = [*b"lpa1", *b"lpa2", *b"lpa3", *b"lpa4", *b"lpa5"];
    const STREAM_LOOP_START_FRAME: u32 = 80;
    // The longest stream loop, `lpa5`, runs 300 frames.
    const STREAM_LONGEST_LOOP_FRAMES: u32 = 300;

    #[derive(Resource, Default)]
    struct StageLog(Vec<(Entity, StageKind, [u8; 4])>);

    fn log_stages(mut events: MessageReader<SchedulerStageEvent>, mut log: ResMut<StageLog>) {
        log.0.extend(
            events
                .read()
                .map(|ev| (ev.actor, ev.stage.stage.kind, ev.stage.stage.id)),
        );
    }

    /// Promyvion-Holla's memory stream `_0g1` holds only its four entry routines directly.
    /// The routines they call and the generators those start sit in the nested `snwg` and
    /// `wg01` directories. Animation 8 runs `open`: `snwg/ws0s` starts the swirl, and 80
    /// frames later `snwg/lph1` loops `lpa1` to `lpa5`. Animation 9 runs `clos`: `snwg/wk0s`
    /// stops emission on `mar1`, `krb1`, `kra1` and `mawa` with stage 0x2D and stops the loops
    /// (docs/feature-census-gaps/world-render.json, gap "Effect stop (0x2D) on a live generator
    /// or haze field"). That the live particles then play out is
    /// [`kuluu_render_effects::particle_sim::ParticleSimulator::stop_generator`]'s contract.
    #[test]
    fn real_dat_promyvion_holla_stream_starts_on_8_and_stops_emission_on_9() {
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(PROMYVION_HOLLA_ZONE_DAT)
        else {
            return;
        };
        let stream = door_dirs(&bytes)
            .remove(&u32::from_le_bytes(STREAM))
            .expect("_0g1 is a door directory");
        assert_eq!(
            stream.kind,
            DoorKind::Swing,
            "_0g1 keys an MZB placement group"
        );
        assert_eq!(
            stream.routine_for(animation::OPEN_DOOR, false),
            Some(SWING_ROUTINES.open)
        );
        assert_eq!(
            stream.routine_for(animation::CLOSE_DOOR, false),
            Some(SWING_ROUTINES.close)
        );

        let tree = &stream.assets.routine_tree;
        let nested = [STREAM, STREAM_ROUTINES];
        for name in STREAM_LOOPS.iter().chain([b"ws0s", b"wk0s"]) {
            let routine = tree
                .resolve(&nested, name)
                .unwrap_or_else(|| panic!("{} resolves", String::from_utf8_lossy(name)));
            for t in &routine.stages {
                if t.stage.kind != StageKind::Particle {
                    continue;
                }
                let id = t.stage.id;
                assert!(
                    stream.assets.particle_def(t.stage.local_dir, &id).is_some()
                        || stream.assets.sound_defs.contains_key(&id),
                    "{} starts {}, which the directory tree holds",
                    String::from_utf8_lossy(name),
                    String::from_utf8_lossy(&id)
                );
            }
        }

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<ZoneDoors>()
            .init_resource::<StageLog>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<kuluu_render_effects::scheduler_runtime::CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    trigger_zone_doors,
                    kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                    kuluu_render_effects::scheduler_runtime::dispatch_routine_control_stages,
                    log_stages,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<ZoneDoors>()
            .dirs
            .insert(u32::from_le_bytes(STREAM), stream);
        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        let see_stream = |app: &mut App, animation: u8| {
            let mut door = door_entity(DOOR_ENTITY_ID, animation);
            door.look = Some(EntityLook::Door {
                size: 2,
                door_id: Some(STREAM),
            });
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = vec![door];
            step(app, 0.0);
        };
        let run = |app: &mut App, frames: u32| {
            for _ in 0..frames {
                step(app, 1.0);
            }
        };
        let take_log =
            |app: &mut App| std::mem::take(&mut app.world_mut().resource_mut::<StageLog>().0);
        let ids = |log: &[(Entity, StageKind, [u8; 4])], kind: StageKind| -> HashSet<[u8; 4]> {
            log.iter()
                .filter(|(actor, k, _)| *actor == npc && *k == kind)
                .map(|(_, _, id)| *id)
                .collect()
        };
        let loops = |app: &App| -> HashSet<[u8; 4]> {
            app.world()
                .get::<ActiveSchedulers>(npc)
                .map(|s| {
                    s.routine_names()
                        .filter(|name| STREAM_LOOPS.contains(name))
                        .collect()
                })
                .unwrap_or_default()
        };

        see_stream(&mut app, animation::CLOSE_DOOR);
        run(&mut app, 2);
        assert!(
            ids(&take_log(&mut app), StageKind::Particle).is_empty(),
            "a stream that arrives closed starts nothing"
        );

        see_stream(&mut app, animation::OPEN_DOOR);
        run(&mut app, 1);
        let started = ids(&take_log(&mut app), StageKind::Particle);
        for id in &STREAM_STOPPED[..3] {
            assert!(
                started.contains(id),
                "8 starts {} through snwg/ws0s",
                String::from_utf8_lossy(id)
            );
        }
        run(&mut app, STREAM_LOOP_START_FRAME + 10);
        assert_eq!(
            loops(&app),
            HashSet::from(STREAM_LOOPS),
            "snwg/lph1 loops lpa1 to lpa5"
        );
        assert!(
            ids(&take_log(&mut app), StageKind::Particle).contains(b"mawa"),
            "snwg/lpa5 starts mawa"
        );

        see_stream(&mut app, animation::CLOSE_DOOR);
        run(&mut app, 1);
        assert_eq!(
            ids(&take_log(&mut app), StageKind::StopParticle),
            HashSet::from(STREAM_STOPPED),
            "9 stops emission on the four stream generators of the door NPC"
        );
        assert!(loops(&app).is_empty(), "9 stops every stream loop");

        run(&mut app, STREAM_LONGEST_LOOP_FRAMES + 10);
        let restarted = ids(&take_log(&mut app), StageKind::Particle);
        assert!(
            STREAM_STOPPED.iter().all(|id| !restarted.contains(id)),
            "no stream generator restarts after 9: {restarted:?}"
        );
    }

    /// s2c 0x038 runs the same entry routines as the animation byte does, on a door that stays
    /// closed. A key that no door directory holds starts nothing.
    #[test]
    fn real_dat_promyvion_holla_stream_runs_on_server_routine_open_and_clos() {
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(PROMYVION_HOLLA_ZONE_DAT)
        else {
            return;
        };
        let doors = ZoneDoors::from_dat(&bytes);

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<StageLog>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<kuluu_render_effects::scheduler_runtime::CutsceneMotionDone>()
            .insert_resource(doors)
            .add_systems(
                Update,
                (
                    trigger_server_door_routines,
                    trigger_zone_doors,
                    kuluu_render_effects::scheduler_runtime::tick_active_schedulers,
                    kuluu_render_effects::scheduler_runtime::dispatch_routine_control_stages,
                    log_stages,
                )
                    .chain(),
            );
        let npc = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(DOOR_ENTITY_ID, npc);
        let see_door = |app: &mut App, animation: u8| {
            let mut door = door_entity(DOOR_ENTITY_ID, animation);
            door.look = Some(EntityLook::Door {
                size: 2,
                door_id: Some(STREAM),
            });
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = vec![door];
            step(app, 0.0);
        };
        let send = |app: &mut App, key: &[u8; 4]| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                    actor_id: DOOR_ENTITY_ID,
                    target_id: DOOR_ENTITY_ID,
                    key: *key,
                    zone_id: 0,
                    zone_dat: false,
                });
            step(app, 0.0);
        };
        let run = |app: &mut App, frames: u32| {
            for _ in 0..frames {
                step(app, 1.0);
            }
        };
        let take_log =
            |app: &mut App| std::mem::take(&mut app.world_mut().resource_mut::<StageLog>().0);
        let ids = |log: &[(Entity, StageKind, [u8; 4])], kind: StageKind| -> HashSet<[u8; 4]> {
            log.iter()
                .filter(|(actor, k, _)| *actor == npc && *k == kind)
                .map(|(_, _, id)| *id)
                .collect()
        };
        let loops = |app: &App| -> HashSet<[u8; 4]> {
            app.world()
                .get::<ActiveSchedulers>(npc)
                .map(|s| {
                    s.routine_names()
                        .filter(|name| STREAM_LOOPS.contains(name))
                        .collect()
                })
                .unwrap_or_default()
        };

        see_door(&mut app, animation::CLOSE_DOOR);
        run(&mut app, 2);
        take_log(&mut app);
        send(&mut app, b"none");
        run(&mut app, 2);
        assert!(app.world().get::<ActiveSchedulers>(npc).is_none());

        send(&mut app, &SWING_ROUTINES.open);
        run(&mut app, 1);
        let started = ids(&take_log(&mut app), StageKind::Particle);
        for id in &STREAM_STOPPED[..3] {
            assert!(
                started.contains(id),
                "open starts {}",
                String::from_utf8_lossy(id)
            );
        }
        run(&mut app, STREAM_LOOP_START_FRAME + 10);
        assert_eq!(loops(&app), HashSet::from(STREAM_LOOPS));
        assert_eq!(
            app.world().get::<ZoneDoorNpc>(npc).map(|n| n.animation),
            Some(animation::CLOSE_DOOR)
        );

        take_log(&mut app);
        send(&mut app, &SWING_ROUTINES.close);
        run(&mut app, 1);
        assert_eq!(
            ids(&take_log(&mut app), StageKind::StopParticle),
            HashSet::from(STREAM_STOPPED)
        );
        assert!(loops(&app).is_empty());

        see_door(&mut app, animation::OPEN_DOOR);
        run(&mut app, 1);
        let reopened = ids(&take_log(&mut app), StageKind::Particle);
        assert!(reopened.contains(&STREAM_STOPPED[0]), "8 still runs open");
    }

    #[test]
    fn a_server_routine_takes_the_first_door_directory_in_file_order() {
        let mut doors = ZoneDoors::default();
        for (four_cc, order) in [(1u32, 1usize), (2, 0), (3, 2)] {
            let mut dir = swing_dir(1.0);
            dir.order = order;
            doors.dirs.insert(four_cc, dir);
        }
        let first = doors.first_holding(&SWING_ROUTINES.open);
        assert_eq!(first.map(|dir| dir.order), Some(0));
        assert!(doors.first_holding(b"none").is_none());
    }

    /// The door stream's `mar1` and `mawa` generators link a D3m `maru` and an MMB `wpw1` that
    /// the zone effect directory holds, outside `_0g1`. The reference starts both when the door
    /// opens (docs/paired-door-dwfc417-impl-door2-w98-20261206.json); Kuluu dropped the stage
    /// because neither mesh resolved from the door directory.
    #[test]
    fn real_dat_promyvion_holla_stream_mar1_and_mawa_resolve_zone_effect_meshes() {
        use kuluu_render_effects::particle_sim::routine_mesh_summary;
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(PROMYVION_HOLLA_ZONE_DAT)
        else {
            return;
        };
        let stream = door_dirs(&bytes)
            .remove(&u32::from_le_bytes(STREAM))
            .expect("_0g1 is a door directory");
        for id in [b"mar1", b"mawa"] {
            let (dir, def) = stream
                .assets
                .particle_def_scoped(STREAM_ROUTINES, id)
                .unwrap_or_else(|| panic!("{} is read", String::from_utf8_lossy(id)));
            assert!(
                routine_mesh_summary(&stream.assets, dir, def).is_some(),
                "{} draws a mesh from the door directory's assets",
                String::from_utf8_lossy(id)
            );
        }
    }

    /// The torch fire of `_m70` links the sheets `kem1` and `h_c ` of the zone effect directory.
    /// Without their textures they drew as flat squares.
    #[test]
    fn real_dat_castle_oztroja_torch_sheets_bind_their_zone_textures() {
        use kuluu_render_effects::particle_sim::{routine_mesh_summary, D3mDrawPath};
        const CASTLE_OZTROJA_ZONE_DAT: u32 = 251;
        const FIRE_ROUTINES: [u8; 4] = *b"eva1";
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(CASTLE_OZTROJA_ZONE_DAT) else {
            return;
        };
        let torch = door_dirs(&bytes)
            .remove(&u32::from_le_bytes(*b"_m70"))
            .expect("_m70 is a door directory");
        for id in [b"kem ", b"kem2", b"hs  ", b"hs2 "] {
            let name = String::from_utf8_lossy(id);
            let (dir, def) = torch
                .assets
                .particle_def_scoped(FIRE_ROUTINES, id)
                .unwrap_or_else(|| panic!("{name} is read"));
            let (path, textured, _) =
                routine_mesh_summary(&torch.assets, dir, def).expect("the sheet resolves");
            assert_eq!(path, D3mDrawPath::D3m, "{name}");
            assert!(textured, "{name} binds its sheet's texture");
        }
    }

    /// 29 door generators of the two Riverne sites and Stellar Fulcrum link a weighted mesh that
    /// only the zone effect directory holds.
    #[test]
    fn real_dat_door_generators_take_the_zone_weighted_mesh_they_link() {
        use ffxi_dat::particle_gen::ParticleMeshKind;
        use kuluu_render_effects::particle_sim::{routine_mesh_summary, D3mDrawPath};
        for (file, expected) in [(129, 6), (130, 9), (279, 14)] {
            let Some(bytes) = kuluu_render_core::test_support::zone_dat(file) else {
                return;
            };
            let mut inherited = 0;
            for dir in door_dirs(&bytes).into_values() {
                let assets = &dir.assets;
                for (&(local, name), def) in &assets.particle_defs_by_dir {
                    if def.mesh_kind != ParticleMeshKind::WeightedMesh
                        || assets.weighted_meshes.contains_key(&(local, def.mesh_id))
                    {
                        continue;
                    }
                    let label = format!(
                        "file {file} {}/{}",
                        String::from_utf8_lossy(&local),
                        String::from_utf8_lossy(&name)
                    );
                    let corners = assets
                        .weighted_mesh(local, &def.mesh_id)
                        .unwrap_or_else(|| panic!("{label} finds its mesh"))
                        .corners
                        .len();
                    assert_eq!(
                        routine_mesh_summary(assets, local, def),
                        Some((D3mDrawPath::D3m, true, corners)),
                        "{label}"
                    );
                    inherited += 1;
                }
            }
            assert_eq!(inherited, expected, "file {file}");
        }
    }

    /// An inherited mesh takes the zone's texture link. A mesh the door holds keeps its own.
    #[test]
    fn an_inherited_mesh_brings_its_texture_link() {
        use ffxi_dat::sprite_sheet::ParticleSpriteSheet;
        use kuluu_render_gfx::action_assets::TextureLink;
        const OWN: [u8; 4] = *b"own ";
        const ZONE_ONLY: [u8; 4] = *b"kem1";
        const DOOR_LINK: [u8; 16] = *b"door    own     ";
        const ZONE_LINK: [u8; 16] = *b"effect  kem1    ";
        let assets = |names: &[[u8; 4]], link: [u8; 16]| {
            let mut assets = ActionAssets::default();
            for &name in names {
                let sheet = ParticleSpriteSheet {
                    frames: Vec::new(),
                    category: String::new(),
                    id: String::new(),
                };
                assets.sprite_sheets.insert(name, sheet);
                assets.texture_links.flat.insert(
                    (ChunkKind::SpriteSheet as u8, name),
                    TextureLink {
                        name: link,
                        tier1: None,
                        zone_local_half: None,
                        later: Vec::new(),
                    },
                );
            }
            assets
        };
        let mut door = assets(&[OWN], DOOR_LINK);
        inherit_zone_resources(&mut door, &assets(&[OWN, ZONE_ONLY], ZONE_LINK));
        let link = |name| {
            door.texture_links
                .get(ChunkKind::SpriteSheet, *b"eva1", name)
                .expect("the sheet has a link")
                .name
        };
        assert_eq!(link(OWN), DOOR_LINK);
        assert_eq!(link(ZONE_ONLY), ZONE_LINK);
    }

    /// The lit lamp's `lton` resolves both generators to drawable meshes. The glass glow
    /// `RR09` names no D3m: it links the zone MMB `rnp2`, textured with `trrp`, and draws
    /// through the MMB table. The halo `sw09` is the camera-facing sheet `light2`. Both add
    /// with SRCALPHA / ONE, so both composite on stored bytes
    /// (docs/door-type-lamp-light-routines-static-research-20261205.md).
    #[test]
    fn real_dat_lower_jeuno_lit_lamp_draws_its_glass_and_halo() {
        use ffxi_dat::particle_gen::{ParticleBlend, ParticleMeshKind};
        use kuluu_render_effects::ffxi_particle_material::FfxiParticleMaterial;
        use kuluu_render_effects::particle_sim::{routine_mesh_summary, D3mDrawPath};

        let Some(bytes) = kuluu_render_core::test_support::zone_dat(LOWER_JEUNO_ZONE_DAT) else {
            return;
        };
        let dirs = door_dirs(&bytes);
        let lamp = dirs
            .get(&u32::from_le_bytes(LAMP))
            .expect("_l00 is a door directory");
        let open = lamp
            .routine_for(animation::OPEN_DOOR, false)
            .expect("animation 8 has a routine");
        let evst = lamp.active(&open).expect("evst flattens");
        let start = evst
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::StartLoopingRoutine)
            .expect("evst starts a loop");
        let tree = &lamp.assets.routine_tree;
        let from = tree
            .dir_of(&open, start.stage.local_dir)
            .expect("evst is in the tree");
        let lton = ActiveScheduler::from_tree(tree, from, &start.stage.id).expect("lton resolves");
        let mut drawn: Vec<_> = lton
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle)
            .map(|t| {
                let id = t.stage.id;
                let (dir, def) = lamp
                    .assets
                    .particle_def_scoped(t.stage.local_dir, &id)
                    .expect("the generator is read");
                (id, *def, routine_mesh_summary(&lamp.assets, dir, def))
            })
            .collect();
        drawn.sort_by_key(|(id, ..)| *id);
        let [(glass_id, glass, glass_mesh), (halo_id, halo, halo_mesh)] = drawn.as_slice() else {
            panic!("lton starts two generators, not {}", drawn.len());
        };

        assert_eq!(*glass_id, LAMP_GLOW);
        assert_eq!(glass.mesh_kind, ParticleMeshKind::StaticMesh);
        assert_eq!(glass.mesh_id, *b"rnp2");
        let rnp2 = &lamp.assets.mmbs[b"rnp2"];
        assert_eq!(rnp2.texture_name, "trrp");
        assert!(lamp.assets.images_by_name.contains_key("trrp"));
        let (path, textured, vertices) = glass_mesh.expect("the glass glow has a mesh");
        assert_eq!(
            path,
            D3mDrawPath::Mmb,
            "the glass draws through the MMB table"
        );
        assert!(textured, "the glass binds trrp");
        assert_eq!(vertices, rnp2.positions.len());

        assert_eq!(*halo_id, *b"sw09");
        assert_eq!(halo.mesh_kind, ParticleMeshKind::SpriteSheet);
        assert!(halo.camera_billboard);
        let sheet = lamp
            .assets
            .sprite_sheet(*b"lt08", &halo.mesh_id)
            .expect("the halo sheet is read");
        assert_eq!(sheet.id, "light2");
        let (path, textured, _) = halo_mesh.expect("the halo has a mesh");
        assert_eq!(path, D3mDrawPath::D3m);
        assert!(textured, "the halo binds light2");

        for (def, mesh) in [(glass, glass_mesh), (halo, halo_mesh)] {
            let (path, ..) = mesh.unwrap();
            assert_eq!(def.blend, ParticleBlend::Additive);
            let material = FfxiParticleMaterial::for_def(def, Some(Handle::default()), 0, path);
            assert!(
                material.byte_space_eligible(),
                "{path:?} adds on stored bytes"
            );
        }
    }

    #[test]
    fn the_mog_house_door_arrow_rests_on_the_middle_of_its_leaves() {
        // Two leaves of one doorway, each 2 across and 3 tall.
        let corners = [
            Vec3::new(-2.0, 0.0, 5.0),
            Vec3::new(0.0, 3.0, 5.0),
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(2.0, 3.0, 5.0),
        ];
        let point = door_cursor_point(corners.into_iter()).expect("leaves present");
        assert!((point - Vec3::new(0.0, 3.0 * MH_DOOR_CURSOR_HEIGHT, 5.0)).length() < 1e-5);
        assert_eq!(door_cursor_point(std::iter::empty()), None);
    }
}
