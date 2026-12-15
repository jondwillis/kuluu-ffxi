#![cfg(not(target_arch = "wasm32"))]

//! Lift platforms. The server only says which leg a lift is on, on the
//! platform entity's animation byte, and when it began, in the 0x0E name block;
//! it never moves the platform or anyone standing on it. The platform's `@`
//! FourCC is at once its MZB placement group, the zone-DAT directory holding
//! its `mv01` / `mv10` routines and the tag of the RID box that states its two
//! floor heights.
//!
//! The reference binds a platform entity to the shaft its server label names
//! and moves the deck to the upper floor on animation 11 and to the lower floor
//! on 10, the opposite of the names LandSandBoat gives the two bytes
//! (`docs/lift-observations.md`). Binding by position instead, with the bytes
//! read by their names, inverts twice and happens to match Metalworks, whose
//! labels name the other shaft; it fails for a single shaft such as
//! Palborough Mines.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};

use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::generator::Generator;
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{Scheduler, StageKind};
use ffxi_dat::sep::Sep;
use ffxi_dat::zone_interaction::{self, ZoneInteraction};
use ffxi_dat::DatRoot;
use ffxi_proto::decode::animation;
use ffxi_vocab::transport::MODEL_ELEVATOR;
use kuluu_snapshot::EntityLook;

use crate::scene::TrackedEntities;
use crate::scheduler_runtime::{enqueue_routine, ActionAssets, ActiveScheduler, ROUTINE_FPS};
use crate::snapshot::{effective_zone_file_id, SceneState};
use crate::vana_time::{VanaClock, EARTH_EPOCH_UNIX};
use crate::zone_doors::ZoneDoors;

/// `mv<from><to>`: 0 is the RID entry's first floor height (`elevator_bottom_y`,
/// the lower floor), 1 its second. Animation 11 plays `mv01`, 10 plays `mv10`.
const ROUTINE_UP: [u8; 4] = *b"mv01";
const ROUTINE_DOWN: [u8; 4] = *b"mv10";

/// The animation byte that sends the deck to the upper floor. LandSandBoat
/// names it `ELEVATOR_DOWN`.
const LEG_TO_UPPER: u8 = animation::ELEVATOR_DOWN;
/// The animation byte that sends the deck to the lower floor. LandSandBoat
/// names it `ELEVATOR_UP`.
const LEG_TO_LOWER: u8 = animation::ELEVATOR_UP;

/// How far a rider's feet may be from the platform floor and still be carried.
/// The RID box spans the whole shaft, so height is what tells a rider on the
/// platform from someone on the landing above an empty shaft. XIM snaps every
/// actor inside the box; a window around the platform is our inference.
pub const RIDE_CAPTURE_YALMS: f32 = 1.5;

/// How fast a rider's feet follow the deck, per reference frame at
/// [`RIDER_FRAME_HZ`], for the lifts whose rides were measured. The rate is a
/// property of the shaft, not of the leg:
///
/// - Metalworks (`@6l0`, `@6l1`): the first descent falls 0.1991 a frame, the
///   first ascent rises 0.3982 a frame (docs/rid-door-lift-contact-reference-w-res-t-20261213.json,
///   S2b and S2g). The leg is 11.95 yalms, so 2 s down and 1 s up, though the
///   deck's own routine takes 8 s.
/// - Fort Ghelsba (`@3x0`): 0.13434 a frame both ways, 180 frames for the 24.18
///   yalm leg (docs/lift-observations.md, Fort Ghelsba riders). The deck's
///   routine takes 6.67 s and the server states 7 s; neither sets the rate.
///
/// The ride length, the deck's speed over the leg and the frame rate do not
/// predict these. Metalworks and Fort Ghelsba legs differ by a factor 2 in
/// length and by 2.7 to 5 in rider speed, and the deck of a lift whose rider rate
/// is unmeasured (Palborough Mines rode as fast as its deck, 7.1 to 8.1 s for
/// 33.14 yalms) is followed by the rider instead.
pub const RIDER_DESCENT_PER_FRAME: f32 = 0.1991;
pub const RIDER_ASCENT_PER_FRAME: f32 = 0.3982;
pub const FORT_GHELSBA_RIDER_PER_FRAME: f32 = 0.13434;
pub const RIDER_FRAME_HZ: f32 = 30.0;

/// The measured rider rate of a lift's shaft tag, per reference frame, for a
/// rider whose feet are `descending` (z grows down) or not. `None` for a lift
/// whose ride was not measured against its deck.
fn measured_rider_rate(tag: [u8; 4], descending: bool) -> Option<f32> {
    match &tag {
        b"@6l0" | b"@6l1" => Some(if descending {
            RIDER_DESCENT_PER_FRAME
        } else {
            RIDER_ASCENT_PER_FRAME
        }),
        b"@3x0" => Some(FORT_GHELSBA_RIDER_PER_FRAME),
        _ => None,
    }
}

/// Whether the local player is carried by a lift deck. Held across ticks so a
/// rider stays captured while the deck runs ahead of the feet.
#[derive(Debug, Default, Clone, Copy)]
pub struct LiftRider {
    riding: bool,
}

impl LiftRider {
    pub fn is_riding(&self) -> bool {
        self.riding
    }
}

#[derive(Debug, Default, Clone)]
pub struct ShaftDir {
    pub routines: Vec<Scheduler>,
    pub seps: HashMap<[u8; 4], Sep>,
    pub generators: HashMap<[u8; 4], Generator>,
}

impl ShaftDir {
    fn has(&self, name: &[u8; 4]) -> bool {
        self.routines.iter().any(|s| &s.name == name)
    }

    /// The routine's travel stage length in seconds, when it states one.
    pub fn travel_secs(&self, routine: &[u8; 4]) -> Option<f32> {
        let scheduler = self.routines.iter().find(|s| &s.name == routine)?;
        scheduler
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::ElevatorTravel)
            .map(|t| f32::from(t.stage.duration_frames) / ROUTINE_FPS)
    }
}

#[derive(Debug, Clone)]
pub struct Shaft {
    pub rect: ZoneInteraction,
    pub dir: ShaftDir,
}

#[derive(Resource, Default)]
pub struct ZoneElevators {
    /// Scopes the state to one zone DAT the way `ZoneDoors::source_file_id` does:
    /// a zone warp keeps `AppPhase::InGame`, so no `OnExit` runs.
    source_file_id: Option<u32>,
    shafts: HashMap<u32, Shaft>,
    /// Current platform height per FourCC, FFXI-native y (grows down).
    heights: HashMap<u32, f32>,
    /// Floor each platform's current leg ends at. A rider is carried to it at
    /// the rider rates, whatever the drawn deck is doing.
    destinations: HashMap<u32, f32>,
    load: Option<Task<HashMap<u32, Shaft>>>,
}

impl ZoneElevators {
    pub fn from_dat(bytes: &[u8]) -> Self {
        Self {
            shafts: shafts(bytes),
            ..Self::default()
        }
    }

    pub fn shaft(&self, four_cc: u32) -> Option<&Shaft> {
        self.shafts.get(&four_cc)
    }

    /// The shaft a platform entity drives: the one its wire FourCC names,
    /// else the one whose RID box holds the entity's wire position. `wire` is
    /// (x, y, z) as the position packets carry them, z the vertical.
    pub fn shaft_for(&self, wire: [f32; 3], labelled: Option<u32>) -> Option<u32> {
        let native = [wire[0], wire[2], wire[1]];
        labelled
            .filter(|cc| self.shafts.contains_key(cc))
            .or_else(|| {
                self.shafts
                    .iter()
                    .find_map(|(four_cc, shaft)| shaft.rect.contains(native).then_some(*four_cc))
            })
    }

    pub fn insert_shaft(&mut self, shaft: Shaft) {
        self.shafts.insert(shaft.rect.rect_id(), shaft);
    }

    pub fn set_height(&mut self, four_cc: u32, y: f32) {
        self.heights.insert(four_cc, y);
    }

    pub fn set_destination(&mut self, four_cc: u32, y: f32) {
        self.destinations.insert(four_cc, y);
    }

    pub fn height(&self, four_cc: u32) -> Option<f32> {
        self.heights.get(&four_cc).copied()
    }

    /// The platform height under a rider, or `None` when the wire position is
    /// not on any lift. `wire` is (x, y, z) as c2s 0x015 carries them: z is the
    /// vertical, growing down.
    pub fn ride_height(&self, wire: [f32; 3]) -> Option<f32> {
        let native = [wire[0], wire[2], wire[1]];
        self.shafts.iter().find_map(|(four_cc, shaft)| {
            let y = self.height(*four_cc)?;
            (shaft.rect.contains(native) && (native[1] - y).abs() <= RIDE_CAPTURE_YALMS)
                .then_some(y)
        })
    }

    /// Whether `wire` is on a lift ride: inside a shaft, between the deck and the
    /// floor its current leg ends at. The window is wider than
    /// [`Self::ride_height`]'s, so a rider lagging the deck is still in it. Without
    /// a leg it is the deck's capture band alone.
    pub fn in_shaft(&self, wire: [f32; 3]) -> bool {
        let native = [wire[0], wire[2], wire[1]];
        self.shafts.iter().any(|(four_cc, shaft)| {
            let Some(&deck) = self.heights.get(four_cc) else {
                return false;
            };
            let end = self.destinations.get(four_cc).copied().unwrap_or(deck);
            shaft.rect.contains(native)
                && native[1] >= deck.min(end) - RIDE_CAPTURE_YALMS
                && native[1] <= deck.max(end) + RIDE_CAPTURE_YALMS
        })
    }

    /// Where a rider's feet go this tick, or `None` when the player is not on a
    /// lift. A player boards when their feet are within [`RIDE_CAPTURE_YALMS`] of
    /// the deck, then follows it until they leave the shaft box: at the measured
    /// rider rate of the shaft ([`measured_rider_rate`]), or with the drawn deck
    /// where none was measured. `wire` is (x, y, z) as c2s 0x015 carries them.
    pub fn carry(&self, rider: &mut LiftRider, wire: [f32; 3], dt_secs: f32) -> Option<f32> {
        let native = [wire[0], wire[2], wire[1]];
        let found = self.shafts.iter().find_map(|(four_cc, shaft)| {
            if !shaft.rect.contains(native) {
                return None;
            }
            let tag = four_cc.to_le_bytes();
            let target = if measured_rider_rate(tag, false).is_some() {
                self.destinations
                    .get(four_cc)
                    .copied()
                    .or_else(|| self.height(*four_cc))?
            } else {
                self.height(*four_cc)?
            };
            Some((tag, target))
        });
        let Some((tag, deck)) = found else {
            rider.riding = false;
            return None;
        };
        let z = wire[2];
        if !rider.riding && (z - deck).abs() > RIDE_CAPTURE_YALMS {
            return None;
        }
        rider.riding = true;
        let diff = deck - z;
        let Some(per_frame) = measured_rider_rate(tag, diff > 0.0) else {
            return Some(deck);
        };
        let step = per_frame * RIDER_FRAME_HZ * dt_secs.max(0.0);
        Some(z + diff.clamp(-step, step))
    }

    /// The deck height a remote actor is drawn at, or `None` when it is not in a
    /// lift box. The reference draws every other actor inside a shaft box on the
    /// deck, whatever its server height (`docs/lift-observations.md`, Fort Ghelsba
    /// riders). `wire` is (x, y, z) with z the vertical, growing down.
    pub fn remote_deck_height(&self, wire: [f32; 3]) -> Option<f32> {
        let native = [wire[0], wire[2], wire[1]];
        self.shafts.iter().find_map(|(four_cc, shaft)| {
            let y = self.height(*four_cc)?;
            shaft.rect.contains(native).then_some(y)
        })
    }

    /// Whether a rider's deck height may still arrive for `wire`: the zone's shafts
    /// are still loading, or `wire` stands in a shaft box whose platform has not
    /// been posed yet. A placement waits on this before it grounds the player.
    /// With no shaft load for `zone_file_id`, as without a DAT root, there is
    /// nothing to wait for.
    pub fn deck_pending(&self, wire: [f32; 3], zone_file_id: Option<u32>) -> bool {
        if self.source_file_id != zone_file_id {
            return false;
        }
        if self.load.is_some() {
            return true;
        }
        let native = [wire[0], wire[2], wire[1]];
        self.shafts
            .iter()
            .any(|(four_cc, shaft)| shaft.rect.contains(native) && self.height(*four_cc).is_none())
    }

    fn clear_zone_state(&mut self) {
        self.shafts.clear();
        self.heights.clear();
        self.destinations.clear();
        self.load = None;
    }
}

/// Where a platform is `elapsed_secs` into the leg `animation` names, between the
/// RID entry's two floor heights; `None` when the byte is not a lift leg. A leg
/// with no known length, or one that has run its course, rests at its destination.
pub fn platform_height(
    rect: &ZoneInteraction,
    animation: u8,
    elapsed_secs: Option<f32>,
    travel_secs: Option<f32>,
) -> Option<f32> {
    let (from, to) = match animation {
        LEG_TO_UPPER => (rect.elevator_bottom_y, rect.elevator_top_y),
        LEG_TO_LOWER => (rect.elevator_top_y, rect.elevator_bottom_y),
        _ => return None,
    };
    let progress = match (elapsed_secs, travel_secs) {
        (Some(elapsed), Some(travel)) if travel > 0.0 => (elapsed / travel).clamp(0.0, 1.0),
        _ => 1.0,
    };
    Some(from + (to - from) * progress)
}

pub fn routine_for(animation: u8) -> Option<[u8; 4]> {
    match animation {
        LEG_TO_UPPER => Some(ROUTINE_UP),
        LEG_TO_LOWER => Some(ROUTINE_DOWN),
        _ => None,
    }
}

fn shaft_dirs(bytes: &[u8]) -> HashMap<u32, ShaftDir> {
    fn walk(node: &ChunkNode<'_>, out: &mut HashMap<u32, ShaftDir>) {
        for child in &node.children {
            if child.children.is_empty() {
                continue;
            }
            let mut dir = ShaftDir::default();
            for entry in &child.children {
                let c = &entry.chunk;
                match ChunkKind::from_u8(c.kind) {
                    Some(ChunkKind::Scheduler) => {
                        if let Ok(s) = Scheduler::parse_in_dir(child.chunk.name, c.name, c.data) {
                            dir.routines.push(s);
                        }
                    }
                    Some(ChunkKind::Sep) => {
                        if let Ok(s) = Sep::parse(c.name, c.data) {
                            dir.seps.insert(c.name, s);
                        }
                    }
                    Some(ChunkKind::Generator) => {
                        if let Ok(Some(g)) = Generator::parse(c.name, c.data) {
                            dir.generators.insert(c.name, g);
                        }
                    }
                    _ => {}
                }
            }
            if dir.has(&ROUTINE_UP) || dir.has(&ROUTINE_DOWN) {
                out.insert(u32::from_le_bytes(child.chunk.name), dir);
            }
            walk(child, out);
        }
    }
    let mut out = HashMap::new();
    walk(&walk_tree(bytes), &mut out);
    out
}

/// Every lift in a zone DAT: an `@`-tagged RID entry joined to the routine
/// directory of the same FourCC. A shaft with either half missing has no
/// motion the client can play, so it is left out.
pub fn shafts(bytes: &[u8]) -> HashMap<u32, Shaft> {
    let mut dirs = shaft_dirs(bytes);
    zone_interaction::from_dat(bytes)
        .unwrap_or_default()
        .into_iter()
        .filter(ZoneInteraction::is_elevator)
        .filter_map(|rect| {
            let dir = dirs.remove(&rect.rect_id())?;
            Some((rect.rect_id(), Shaft { rect, dir }))
        })
        .collect()
}

fn load_shafts(root: &DatRoot, file_id: u32) -> HashMap<u32, Shaft> {
    let bytes = root
        .resolve(file_id)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .unwrap_or_default();
    shafts(&bytes)
}

pub fn sync_zone_elevators(
    scene_state: Res<SceneState>,
    mut lifts: ResMut<ZoneElevators>,
    dat_root: Res<crate::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    let current = effective_zone_file_id(&scene_state.snapshot);
    if current != lifts.source_file_id {
        lifts.source_file_id = current;
        lifts.clear_zone_state();
        if let Some(file_id) = current {
            let root = root.clone();
            lifts.load =
                Some(AsyncComputeTaskPool::get().spawn(async move { load_shafts(&root, file_id) }));
        }
    }
    let Some(task) = &mut lifts.load else { return };
    let Some(data) = future::block_on(future::poll_once(task)) else {
        return;
    };
    info!(
        "elevators: DAT {:?} -> {} lift shaft(s)",
        lifts.source_file_id,
        data.len()
    );
    lifts.shafts = data;
    lifts.load = None;
}

/// A lift platform entity, tagged once its FourCC matched a shaft.
#[derive(Component, Debug, Clone, Copy)]
pub struct ElevatorNpc {
    pub four_cc: u32,
    /// Last animation byte acted on; the server repeats it on every 0x0E.
    pub animation: u8,
}

fn shaft_label(four_cc: u32) -> String {
    String::from_utf8_lossy(&four_cc.to_le_bytes()).into_owned()
}

/// Poses every platform from the wire's leg + timestamp, and starts the leg's
/// routine (its sounds and effects) when the byte changes. A platform first
/// seen mid-leg takes its computed height silently, as a door first seen open
/// takes its pose.
pub fn drive_elevators(
    scene_state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    clock: Res<VanaClock>,
    mut lifts: ResMut<ZoneElevators>,
    mut doors: ResMut<ZoneDoors>,
    mut q_npc: Query<&mut ElevatorNpc>,
    mut commands: Commands,
) {
    if lifts.shafts.is_empty() {
        return;
    }
    let now = clock.earth_unix_now() - EARTH_EPOCH_UNIX as f64;
    let lifts = &mut *lifts;
    for wire in &scene_state.snapshot.entities {
        let Some(EntityLook::Transport {
            size: MODEL_ELEVATOR,
            model_id,
            animation_start,
            travel_secs,
        }) = wire.look
        else {
            continue;
        };
        let Some(four_cc) = lifts.shaft_for([wire.pos.x, wire.pos.y, wire.pos.z], model_id) else {
            continue;
        };
        let Some(shaft) = lifts.shafts.get(&four_cc) else {
            continue;
        };
        let Some(routine) = routine_for(wire.animation) else {
            continue;
        };
        let travel = shaft
            .dir
            .travel_secs(&routine)
            .or(travel_secs.map(f32::from));
        let elapsed = animation_start.map(|start| (now - f64::from(start)).max(0.0) as f32);
        let Some(height) = platform_height(&shaft.rect, wire.animation, elapsed, travel) else {
            continue;
        };
        lifts.heights.insert(four_cc, height);
        if let Some(rest) = platform_height(&shaft.rect, wire.animation, None, None) {
            lifts.destinations.insert(four_cc, rest);
        }
        doors.set_platform_height(four_cc, height);

        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        let changed = match q_npc.get_mut(entity) {
            Ok(mut npc) => {
                if npc.animation == wire.animation {
                    continue;
                }
                npc.animation = wire.animation;
                true
            }
            Err(_) => {
                commands.entity(entity).try_insert(ElevatorNpc {
                    four_cc,
                    animation: wire.animation,
                });
                false
            }
        };
        if !changed {
            continue;
        }
        let Some(active) = ActiveScheduler::from_main(&shaft.dir.routines, &routine) else {
            continue;
        };
        enqueue_routine(&mut commands, entity, active.with_target(Some(entity)));
        commands.entity(entity).try_insert_if_new(ActionAssets {
            seps: shaft.dir.seps.clone(),
            generators: shaft.dir.generators.clone(),
            ..Default::default()
        });
        info!(
            "elevators: {} runs {} over {:?}s",
            shaft_label(four_cc),
            String::from_utf8_lossy(&routine),
            travel
        );
    }
}

pub struct ElevatorsPlugin;

impl Plugin for ElevatorsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneElevators>().add_systems(
            Update,
            (sync_zone_elevators, drive_elevators)
                .chain()
                .before(crate::scheduler_runtime::tick_active_schedulers),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::{SchedulerStage, TimedStage};

    const SHAFT: [u8; 4] = *b"@6l0";
    const LOWER_FLOOR_Y: f32 = 1.962;
    const UPPER_FLOOR_Y: f32 = -9.983;
    const TRAVEL_FRAMES: u16 = 480;

    fn shaft_rect() -> ZoneInteraction {
        ZoneInteraction {
            position: [-56.0, -13.1, -12.0],
            rect_class: 0,
            orientation: [0.0; 3],
            size: [5.15, 31.475, 5.15],
            source_id: ffxi_dat::datid::DatId(SHAFT),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: LOWER_FLOOR_Y,
            elevator_top_y: UPPER_FLOOR_Y,
        }
    }

    fn travel_stage(duration: u16) -> TimedStage {
        TimedStage {
            frame: 0,
            stage: SchedulerStage {
                hand_off_to: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind: StageKind::ElevatorTravel,
                raw_type: 0x1D,
                delay_frames: duration,
                duration_frames: duration,
                id: [0; 4],
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                spell_effect: None,
                random_group: None,
                sound_range: None,
                control_flow: None,
                actor_rotation: None,
                animation_mode: None,
                hand: None,
                turn_toward_step_degrees: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
            },
        }
    }

    fn shaft_dir() -> ShaftDir {
        ShaftDir {
            routines: vec![
                Scheduler {
                    name: ROUTINE_UP,
                    stages: vec![travel_stage(TRAVEL_FRAMES)],
                },
                Scheduler {
                    name: ROUTINE_DOWN,
                    stages: vec![travel_stage(TRAVEL_FRAMES)],
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn elevator_state_contract() {
        let rect = shaft_rect();
        let dir = shaft_dir();
        let travel = dir.travel_secs(&ROUTINE_UP);
        assert_eq!(travel, Some(TRAVEL_FRAMES as f32 / ROUTINE_FPS));
        assert_eq!(dir.travel_secs(b"mv00"), None);

        // Animation 11 runs floor 0 -> floor 1, so the FFXI y decreases; 10 runs back.
        let near = |a: Option<f32>, b: f32| (a.unwrap() - b).abs() < 1e-4;
        let up = |elapsed| platform_height(&rect, LEG_TO_UPPER, Some(elapsed), travel);
        assert!(near(up(0.0), LOWER_FLOOR_Y));
        assert!(near(up(4.0), (LOWER_FLOOR_Y + UPPER_FLOOR_Y) / 2.0));
        assert!(near(up(8.0), UPPER_FLOOR_Y));
        assert!(
            near(up(500.0), UPPER_FLOOR_Y),
            "a finished leg rests at its floor"
        );
        let down = |elapsed| platform_height(&rect, LEG_TO_LOWER, Some(elapsed), travel);
        assert!(near(down(0.0), UPPER_FLOOR_Y));
        assert!(near(down(8.0), LOWER_FLOOR_Y));
        assert!(
            near(
                platform_height(&rect, LEG_TO_UPPER, None, travel),
                UPPER_FLOOR_Y
            ),
            "no timestamp: the platform is where the leg ends"
        );
        assert!(
            near(
                platform_height(&rect, LEG_TO_UPPER, Some(1.0), None),
                UPPER_FLOOR_Y
            ),
            "no travel length: nothing to interpolate over"
        );
        assert_eq!(
            platform_height(&rect, animation::OPEN_DOOR, Some(1.0), travel),
            None
        );
        assert_eq!(
            routine_for(11),
            Some(ROUTINE_UP),
            "11 rests at the upper floor"
        );
        assert_eq!(
            routine_for(10),
            Some(ROUTINE_DOWN),
            "10 rests at the lower floor"
        );
        assert_eq!(routine_for(animation::NONE), None);

        // A wire travel byte only stands in when the routine states none.
        let wire_travel = Some(f32::from(7u8));
        assert_eq!(
            dir.travel_secs(&ROUTINE_UP).or(wire_travel),
            Some(8.0),
            "the DAT's 480 frames win over LSB's rounded seconds"
        );
        assert_eq!(
            ShaftDir::default().travel_secs(&ROUTINE_UP).or(wire_travel),
            Some(7.0)
        );

        // Riding: a wire position inside the shaft box within reach of the platform
        // is carried; the landing above an empty shaft is not.
        let four_cc = u32::from_le_bytes(SHAFT);
        let mut lifts = ZoneElevators::default();
        lifts.shafts.insert(four_cc, Shaft { rect, dir });
        assert_eq!(
            lifts.ride_height([-56.0, -12.0, LOWER_FLOOR_Y]),
            None,
            "no height yet"
        );
        lifts.heights.insert(four_cc, LOWER_FLOOR_Y);
        let at = |lifts: &ZoneElevators, x, z_h, y_v| lifts.ride_height([x, z_h, y_v]);
        assert_eq!(
            at(&lifts, -56.0, -12.0, LOWER_FLOOR_Y + 0.5),
            Some(LOWER_FLOOR_Y)
        );
        assert_eq!(
            at(&lifts, -56.0, -12.0, LOWER_FLOOR_Y - RIDE_CAPTURE_YALMS),
            Some(LOWER_FLOOR_Y)
        );
        assert_eq!(
            at(&lifts, -56.0, -12.0, UPPER_FLOOR_Y),
            None,
            "upper landing, platform below"
        );
        assert_eq!(
            at(&lifts, -56.0, 12.0, LOWER_FLOOR_Y),
            None,
            "the other shaft"
        );
        assert_eq!(
            at(&lifts, -50.0, -12.0, LOWER_FLOOR_Y),
            None,
            "outside the box"
        );
        lifts.set_height(four_cc, -4.0);
        assert_eq!(
            at(&lifts, -56.0, -12.0, -3.9),
            Some(-4.0),
            "carried mid-shaft"
        );
        assert_eq!(
            at(&lifts, -56.0, -12.0, LOWER_FLOOR_Y),
            None,
            "left behind at the floor"
        );

        // Binding: the wire FourCC names the shaft; the box holding the entity
        // only decides for an unlabelled entity.
        const OTHER_SHAFT: [u8; 4] = *b"@6l1";
        let other_cc = u32::from_le_bytes(OTHER_SHAFT);
        let mut other = shaft_rect();
        other.position[2] = -other.position[2];
        other.source_id = ffxi_dat::datid::DatId(OTHER_SHAFT);
        lifts.insert_shaft(Shaft {
            rect: other,
            dir: ShaftDir::default(),
        });
        let centre_of =
            |rect: &ZoneInteraction| [rect.position[0], rect.position[2], rect.position[1]];
        assert_eq!(
            lifts.shaft_for(centre_of(&rect), Some(other_cc)),
            Some(other_cc),
            "an entity labelled for the other shaft drives that shaft"
        );
        assert_eq!(
            lifts.shaft_for(centre_of(&rect), None),
            Some(four_cc),
            "no label needed inside a box"
        );
        assert_eq!(
            lifts.shaft_for([0.0, 0.0, 0.0], Some(other_cc)),
            Some(other_cc),
            "the label decides outside every box too"
        );
        assert_eq!(
            lifts.shaft_for([0.0, 0.0, 0.0], Some(u32::from_le_bytes(*b"@zzz"))),
            None,
            "a label naming no shaft binds nothing"
        );
        assert_eq!(
            lifts.shaft_for(centre_of(&rect), Some(u32::from_le_bytes(*b"@zzz"))),
            Some(four_cc),
            "an unknown label falls back to the box"
        );
        assert_eq!(lifts.shaft_for([0.0, 0.0, 0.0], None), None);
    }

    fn carry_fixture() -> ZoneElevators {
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect: shaft_rect(),
            dir: shaft_dir(),
        });
        lifts
    }

    /// Wire (x, y, z) inside the shaft box at height `z`.
    fn in_box(z: f32) -> [f32; 3] {
        [-56.0, -12.0, z]
    }

    #[test]
    fn rider_descends_at_the_observed_rate_when_the_deck_jumps() {
        let mut lifts = carry_fixture();
        let cc = u32::from_le_bytes(SHAFT);
        lifts.set_height(cc, UPPER_FLOOR_Y);
        let mut rider = LiftRider::default();
        let mut z = UPPER_FLOOR_Y;
        assert_eq!(lifts.carry(&mut rider, in_box(z), 1.0 / 30.0), Some(z));
        lifts.set_height(cc, LOWER_FLOOR_Y);
        let first = lifts.carry(&mut rider, in_box(z), 1.0 / 30.0).unwrap();
        assert!((first - z - RIDER_DESCENT_PER_FRAME).abs() < 1e-4);
        z = first;
        for _ in 0..59 {
            z = lifts.carry(&mut rider, in_box(z), 1.0 / 30.0).unwrap();
        }
        assert!((z - LOWER_FLOOR_Y).abs() < 1e-3, "{z}");
        assert!(rider.is_riding());
    }

    #[test]
    fn rider_follows_the_leg_destination_not_the_drawn_deck() {
        let mut lifts = carry_fixture();
        let cc = u32::from_le_bytes(SHAFT);
        lifts.set_height(cc, UPPER_FLOOR_Y);
        lifts.set_destination(cc, UPPER_FLOOR_Y);
        let mut rider = LiftRider::default();
        let mut z = UPPER_FLOOR_Y;
        lifts.carry(&mut rider, in_box(z), 1.0 / 30.0).unwrap();
        lifts.set_destination(cc, LOWER_FLOOR_Y);
        for _ in 0..60 {
            z = lifts.carry(&mut rider, in_box(z), 1.0 / 30.0).unwrap();
        }
        assert!((z - LOWER_FLOOR_Y).abs() < 1e-3, "{z}");
    }

    #[test]
    fn rider_ascends_twice_as_fast_and_is_not_dropped() {
        let mut lifts = carry_fixture();
        let cc = u32::from_le_bytes(SHAFT);
        lifts.set_height(cc, LOWER_FLOOR_Y);
        let mut rider = LiftRider::default();
        let mut z = LOWER_FLOOR_Y;
        lifts.carry(&mut rider, in_box(z), 1.0 / 60.0).unwrap();
        lifts.set_height(cc, UPPER_FLOOR_Y);
        for _ in 0..60 {
            z = lifts.carry(&mut rider, in_box(z), 1.0 / 60.0).unwrap();
        }
        assert!((z - UPPER_FLOOR_Y).abs() < 1e-3, "{z}");
    }

    #[test]
    fn player_far_from_the_deck_is_not_boarded() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), LOWER_FLOOR_Y);
        let mut rider = LiftRider::default();
        assert_eq!(lifts.carry(&mut rider, in_box(UPPER_FLOOR_Y), 0.1), None);
        assert!(!rider.is_riding());
        assert!(!lifts.in_shaft(in_box(UPPER_FLOOR_Y)));
        lifts.set_destination(u32::from_le_bytes(SHAFT), UPPER_FLOOR_Y);
        assert!(lifts.in_shaft(in_box(-3.0)));
    }

    #[test]
    fn leaving_the_shaft_releases_the_rider() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), LOWER_FLOOR_Y);
        let mut rider = LiftRider::default();
        lifts.carry(&mut rider, in_box(LOWER_FLOOR_Y), 0.1).unwrap();
        assert_eq!(
            lifts.carry(&mut rider, [-70.0, -12.0, LOWER_FLOOR_Y], 0.1),
            None
        );
        assert!(!rider.is_riding());
    }

    #[test]
    fn remote_actor_in_the_box_is_drawn_on_the_deck_at_any_height() {
        let mut lifts = carry_fixture();
        let cc = u32::from_le_bytes(SHAFT);
        lifts.set_height(cc, LOWER_FLOOR_Y);
        // Fort Ghelsba: a server height 2.2 under the resting deck draws on it.
        assert_eq!(
            lifts.remote_deck_height(in_box(LOWER_FLOOR_Y + 0.2)),
            Some(LOWER_FLOOR_Y)
        );
        // A server height that lags the moving deck follows the deck.
        lifts.set_height(cc, -4.0);
        assert_eq!(lifts.remote_deck_height(in_box(LOWER_FLOOR_Y)), Some(-4.0));
        lifts.set_height(cc, UPPER_FLOOR_Y);
        assert_eq!(
            lifts.remote_deck_height(in_box(LOWER_FLOOR_Y)),
            Some(UPPER_FLOOR_Y)
        );
    }

    #[test]
    fn placement_waits_for_the_deck_height_only_inside_a_box() {
        let mut lifts = carry_fixture();
        let here = in_box(LOWER_FLOOR_Y);
        assert!(lifts.deck_pending(here, None), "platform not posed yet");
        assert!(!lifts.deck_pending([-70.0, -12.0, LOWER_FLOOR_Y], None));
        lifts.set_height(u32::from_le_bytes(SHAFT), LOWER_FLOOR_Y);
        assert!(!lifts.deck_pending(here, None), "deck known");
        assert!(
            !lifts.deck_pending(here, Some(7)),
            "no shafts loaded for this zone"
        );
    }

    #[test]
    fn remote_actor_outside_the_box_keeps_its_ground() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), UPPER_FLOOR_Y);
        assert_eq!(
            lifts.remote_deck_height([-70.0, -12.0, UPPER_FLOOR_Y]),
            None
        );
        let empty = ZoneElevators::default();
        assert_eq!(empty.remote_deck_height(in_box(UPPER_FLOOR_Y)), None);
    }

    #[test]
    fn a_shaft_needs_both_its_rect_and_its_routines() {
        assert!(shafts(&[]).is_empty());
        assert!(ZoneElevators::from_dat(&[])
            .shaft(u32::from_le_bytes(SHAFT))
            .is_none());
    }

    #[test]
    fn installed_metalworks_lifts_join_rect_to_routines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const METALWORKS_ZONE_DAT: u32 = 337;
        let lifts = ZoneElevators {
            shafts: load_shafts(&root, METALWORKS_ZONE_DAT),
            ..Default::default()
        };
        for tag in [b"@6l0", b"@6l1"] {
            let shaft = lifts.shaft(u32::from_le_bytes(*tag)).expect("lift shaft");
            assert_eq!(shaft.dir.travel_secs(&ROUTINE_UP), Some(8.0));
            assert_eq!(shaft.dir.travel_secs(&ROUTINE_DOWN), Some(8.0));
            assert!(shaft.rect.elevator_top_y < shaft.rect.elevator_bottom_y);
        }
        // The reference's two Metalworks platforms (docs/lift-observations.md):
        // each stands in the box the DAT gives the other label and drives the
        // shaft its label names.
        let labelled_6l0 = [-56.01, 12.01, -13.1];
        let labelled_6l1 = [-55.98, -12.02, -13.1];
        let shaft_6l0 = u32::from_le_bytes(*b"@6l0");
        let shaft_6l1 = u32::from_le_bytes(*b"@6l1");
        assert_eq!(
            lifts.shaft_for(labelled_6l0, Some(shaft_6l0)),
            Some(shaft_6l0)
        );
        assert_eq!(
            lifts.shaft_for(labelled_6l1, Some(shaft_6l1)),
            Some(shaft_6l1)
        );
        // Observed at rest: label @6l0 sends 11 and its deck is up; label @6l1
        // sends 10 and its deck is down.
        let rest = |cc, byte| {
            let rect = &lifts.shaft(cc).unwrap().rect;
            platform_height(rect, byte, None, None).unwrap()
        };
        assert_eq!(
            rest(shaft_6l0, 11),
            lifts.shaft(shaft_6l0).unwrap().rect.elevator_top_y
        );
        assert_eq!(
            rest(shaft_6l1, 10),
            lifts.shaft(shaft_6l1).unwrap().rect.elevator_bottom_y
        );
    }

    /// A box at the Fort Ghelsba and Palborough tags, so the carry reads their rates.
    fn tagged_fixture(tag: [u8; 4]) -> (ZoneElevators, u32) {
        let mut rect = shaft_rect();
        rect.source_id = ffxi_dat::datid::DatId(tag);
        rect.position[1] = -20.0;
        rect.size[1] = 80.0;
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect,
            dir: ShaftDir::default(),
        });
        (lifts, u32::from_le_bytes(tag))
    }

    /// Frames a rider needs to cover `from` to `to` at the 30 Hz reference rate.
    fn ride_frames(lifts: &mut ZoneElevators, cc: u32, from: f32, to: f32) -> u32 {
        lifts.set_height(cc, from);
        lifts.set_destination(cc, from);
        let mut rider = LiftRider::default();
        lifts.carry(&mut rider, in_box(from), 1.0 / 30.0).unwrap();
        lifts.set_height(cc, to);
        lifts.set_destination(cc, to);
        let mut z = from;
        let mut frames = 0;
        while (z - to).abs() > 1e-4 && frames < 1000 {
            z = lifts.carry(&mut rider, in_box(z), 1.0 / 30.0).unwrap();
            frames += 1;
        }
        frames
    }

    #[test]
    fn fort_ghelsba_rider_takes_180_frames_both_ways() {
        // Reference ride, both directions: 180 frames at 0.1343, z -28.007 to -52.186.
        const FORT_LOWER: f32 = -28.0067;
        const FORT_UPPER: f32 = -52.1864;
        let (mut lifts, cc) = tagged_fixture(*b"@3x0");
        assert_eq!(ride_frames(&mut lifts, cc, FORT_LOWER, FORT_UPPER), 180);
        assert_eq!(ride_frames(&mut lifts, cc, FORT_UPPER, FORT_LOWER), 180);
    }

    #[test]
    fn metalworks_rider_takes_60_frames_down_and_30_up() {
        let (mut lifts, cc) = tagged_fixture(*b"@6l1");
        assert_eq!(
            ride_frames(&mut lifts, cc, UPPER_FLOOR_Y, LOWER_FLOOR_Y),
            60
        );
        assert_eq!(
            ride_frames(&mut lifts, cc, LOWER_FLOOR_Y, UPPER_FLOOR_Y),
            30
        );
    }

    #[test]
    fn unmeasured_lift_rider_keeps_pace_with_the_drawn_deck() {
        // Palborough Mines: the reference rider rode in 7.1 to 8.1 s, the deck's 8 s.
        let (mut lifts, cc) = tagged_fixture(*b"@3z0");
        let mut rider = LiftRider::default();
        lifts.set_height(cc, LOWER_FLOOR_Y);
        lifts
            .carry(&mut rider, in_box(LOWER_FLOOR_Y), 1.0 / 30.0)
            .unwrap();
        lifts.set_destination(cc, UPPER_FLOOR_Y);
        lifts.set_height(cc, -4.0);
        assert_eq!(
            lifts.carry(&mut rider, in_box(LOWER_FLOOR_Y), 1.0 / 30.0),
            Some(-4.0)
        );
    }
}
