#![cfg(not(target_arch = "wasm32"))]

//! Lift shaft data: the RID boxes joined to their `mv01` / `mv10` routines, the
//! platform height of a leg and the rider state. `elevators` drives the platforms
//! from this data.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::tasks::Task;

use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::generator::Generator;
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{Scheduler, StageKind};
use ffxi_dat::sep::Sep;
use ffxi_dat::zone_interaction::{self, ZoneInteraction};
use ffxi_dat::DatRoot;
use ffxi_proto::decode::animation;

use kuluu_render_core::frame_clock::ROUTINE_FPS;

/// `mv<from><to>`: 0 is the RID entry's first floor height (`elevator_bottom_y`,
/// the lower floor), 1 its second. Animation 11 plays `mv01`, 10 plays `mv10`.
pub const ROUTINE_UP: [u8; 4] = *b"mv01";
pub const ROUTINE_DOWN: [u8; 4] = *b"mv10";

/// The animation byte that sends the deck to the upper floor. LandSandBoat
/// names it `ELEVATOR_DOWN`.
pub const LEG_TO_UPPER: u8 = animation::ELEVATOR_DOWN;
/// The animation byte that sends the deck to the lower floor. LandSandBoat
/// names it `ELEVATOR_UP`.
pub const LEG_TO_LOWER: u8 = animation::ELEVATOR_UP;

/// How far a rider's feet may be from the platform floor and still be carried.
/// The RID box spans the whole shaft, so height is what tells a rider on the
/// platform from someone on the landing above an empty shaft. XIM snaps every
/// actor inside the box; a window around the platform is our inference.
pub const RIDE_CAPTURE_YALMS: f32 = 1.5;

/// Whether the local player is carried by a lift deck. Held across ticks so a
/// rider stays captured when a slow frame moves the deck far from the feet.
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
            .map(|t| t.stage.duration_u32() as f32 / ROUTINE_FPS)
    }

    /// The length of a leg in seconds. The server's travel time sets it, not the
    /// routine's stage: the pinned reference moves the deck for the server's time, and
    /// Fort Ghelsba states 7 s for a 6.67 s stage
    /// (docs/lift-deck-owner-and-camera-carry-implement-084c-w675-20261226.json).
    /// The stage stands in when the server states no time, or 0, which would move the
    /// deck and its riders in one frame.
    pub fn leg_secs(&self, routine: &[u8; 4], server_secs: Option<u8>) -> Option<f32> {
        server_secs
            .filter(|&secs| secs > 0)
            .map(f32::from)
            .or_else(|| self.travel_secs(routine))
    }
}

#[derive(Debug, Clone)]
pub struct Shaft {
    pub rect: ZoneInteraction,
    pub dir: ShaftDir,
}

/// The leg a platform is on, as the client first saw it.
#[derive(Debug, Clone, Copy)]
struct LiftLeg {
    animation: u8,
    start: Option<u32>,
    /// The platform height last published.
    height: f32,
    /// `None` for a platform first seen with no earlier leg, which is drawn
    /// where the server's stamp puts it.
    watched: Option<WatchedLeg>,
}

/// A leg that began while the client watched.
#[derive(Debug, Clone, Copy)]
struct WatchedLeg {
    /// The height the platform left.
    from: f32,
    /// Clock time the client saw the leg begin, and the seconds it then had left.
    seen_at: f64,
    secs: f32,
}

/// The seconds a leg has left at `now`. The reference counts them from its clock's
/// whole seconds, so every ride lasts a whole number of seconds.
fn secs_left(start: Option<u32>, travel_secs: Option<f32>, now: f64) -> f32 {
    start.zip(travel_secs).map_or(0.0, |(start, travel)| {
        (f64::from(start) + f64::from(travel) - now.floor()).max(0.0) as f32
    })
}

/// The current leg of each platform, by FourCC.
#[derive(Debug, Default)]
pub struct LiftLegs(HashMap<u32, LiftLeg>);

impl LiftLegs {
    /// The platform height at `now` on the leg `animation` names. A leg that
    /// begins while the client watches starts at the height the platform has and moves
    /// at a constant rate over the time the server's stamp says is left, so the
    /// seconds gone before the client saw it do not show as a first jump
    /// (docs/lift-ride-start-and-booth-strafe-paired-observations-implement-084c-w497-20261225.json).
    /// A leg stamped later than `now` has not begun.
    /// `start` and `now` are on the server's clock, in seconds.
    pub fn height(
        &mut self,
        four_cc: u32,
        rect: &ZoneInteraction,
        animation: u8,
        start: Option<u32>,
        travel_secs: Option<f32>,
        now: f64,
    ) -> Option<f32> {
        let end = platform_height(rect, animation, None, None)?;
        let mut leg = match self.0.get(&four_cc) {
            Some(leg) if leg.animation == animation && leg.start == start => *leg,
            Some(leg) if start.is_some_and(|start| now.floor() < f64::from(start)) => {
                return Some(leg.height);
            }
            previous => LiftLeg {
                animation,
                start,
                height: end,
                watched: previous.map(|leg| WatchedLeg {
                    from: leg.height,
                    seen_at: now,
                    secs: secs_left(start, travel_secs, now),
                }),
            },
        };
        leg.height = match leg.watched {
            Some(watched) if watched.secs > 0.0 => {
                let progress = ((now - watched.seen_at) as f32 / watched.secs).clamp(0.0, 1.0);
                between(watched.from, end, progress)
            }
            Some(_) => end,
            None => {
                let elapsed = start.map(|start| (now - f64::from(start)).max(0.0) as f32);
                platform_height(rect, animation, elapsed, travel_secs)?
            }
        };
        self.0.insert(four_cc, leg);
        Some(leg.height)
    }
}

/// The shafts of a zone and every `@` box it holds.
pub type ZoneLiftData = (HashMap<u32, Shaft>, Vec<ZoneInteraction>);

#[derive(Resource, Default)]
pub struct ZoneElevators {
    /// Scopes the state to one zone DAT the way `ZoneDoors::source_file_id` does:
    /// a zone warp keeps `AppPhase::InGame`, so no `OnExit` runs.
    pub source_file_id: Option<u32>,
    pub shafts: HashMap<u32, Shaft>,
    /// Current platform height per FourCC, FFXI-native y (grows down). The rider, the
    /// other actors, the deck's collision and the drawn deck all take this one height.
    pub heights: HashMap<u32, f32>,
    /// Floor each platform's current leg ends at.
    pub destinations: HashMap<u32, f32>,
    pub legs: LiftLegs,
    /// Every `@` box of the zone, also one with no routine directory, which
    /// `shafts` leaves out.
    pub boxes: Vec<ZoneInteraction>,
    pub load: Option<Task<ZoneLiftData>>,
}

impl ZoneElevators {
    pub fn from_dat(bytes: &[u8]) -> Self {
        Self {
            shafts: shafts(bytes),
            boxes: elevator_boxes(bytes),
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
    /// [`Self::ride_height`]'s, so feet a frame behind the deck are still in it. Without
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

    /// Whether `wire` is anywhere in a lift box, whatever the deck's height or
    /// whether one is known: the reference's "on an elevator"
    /// (docs/charts/map-refusal-on-carriers.md). `wire` is (x, y, z) with z the
    /// vertical.
    pub fn in_elevator_box(&self, wire: [f32; 3]) -> bool {
        let native = [wire[0], wire[2], wire[1]];
        self.boxes
            .iter()
            .chain(self.shafts.values().map(|shaft| &shaft.rect))
            .any(|rect| rect.contains(native))
    }

    /// Where a rider's feet go this tick, or `None` when the player is not on a
    /// lift. A player boards when their feet are within [`RIDE_CAPTURE_YALMS`] of
    /// the deck, then stands on it until they leave the shaft box. `wire` is
    /// (x, y, z) as c2s 0x015 carries them.
    pub fn carry(&self, rider: &mut LiftRider, wire: [f32; 3]) -> Option<f32> {
        let Some(deck) = self.deck_under(wire) else {
            rider.riding = false;
            return None;
        };
        if !rider.riding && (wire[2] - deck).abs() > RIDE_CAPTURE_YALMS {
            return None;
        }
        rider.riding = true;
        Some(deck)
    }

    /// The deck height an actor is drawn at, or `None` when it is not in a
    /// lift box. The reference puts every actor inside a shaft box on the
    /// deck, whatever its server height (`docs/lift-observations.md`, Fort Ghelsba
    /// riders). `wire` is (x, y, z) with z the vertical, growing down.
    pub fn deck_under(&self, wire: [f32; 3]) -> Option<f32> {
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

    pub fn clear_zone_state(&mut self) {
        self.shafts.clear();
        self.heights.clear();
        self.destinations.clear();
        self.legs.0.clear();
        self.boxes.clear();
        self.load = None;
    }
}

/// The height `progress` of the way between two floors, exact at both of them.
fn between(from: f32, to: f32, progress: f32) -> f32 {
    from * (1.0 - progress) + to * progress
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
    Some(between(from, to, progress))
}

pub fn routine_for(animation: u8) -> Option<[u8; 4]> {
    match animation {
        LEG_TO_UPPER => Some(ROUTINE_UP),
        LEG_TO_LOWER => Some(ROUTINE_DOWN),
        _ => None,
    }
}

pub fn shaft_dirs(bytes: &[u8]) -> HashMap<u32, ShaftDir> {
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

/// Every `@`-tagged RID entry of a zone DAT.
pub fn elevator_boxes(bytes: &[u8]) -> Vec<ZoneInteraction> {
    zone_interaction::from_dat(bytes)
        .unwrap_or_default()
        .into_iter()
        .filter(ZoneInteraction::is_elevator)
        .collect()
}

/// Every lift in a zone DAT: an `@`-tagged RID entry joined to the routine
/// directory of the same FourCC. A shaft with either half missing has no
/// motion the client can play, so it is left out.
pub fn shafts(bytes: &[u8]) -> HashMap<u32, Shaft> {
    let mut dirs = shaft_dirs(bytes);
    elevator_boxes(bytes)
        .into_iter()
        .filter_map(|rect| {
            let dir = dirs.remove(&rect.rect_id())?;
            Some((rect.rect_id(), Shaft { rect, dir }))
        })
        .collect()
}

pub fn load_shafts(root: &DatRoot, file_id: u32) -> HashMap<u32, Shaft> {
    load_lifts(root, file_id).0
}

/// Both halves of [`ZoneLiftData`], from one read of the DAT.
pub fn load_lifts(root: &DatRoot, file_id: u32) -> ZoneLiftData {
    let bytes = root
        .resolve(file_id)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .unwrap_or_default();
    (shafts(&bytes), elevator_boxes(&bytes))
}
