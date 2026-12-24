//! Chocobo departure after a dismount.
//!
//! [`BaselineMountDeparturePlugin`] owns the interval between the server clearing a rider's
//! chocobo and the chocobo leaving the scene. During it:
//!
//! * The mount actor and the rider's seated model stay loaded ([`presented_mount`]).
//! * Both actors run their own `coff` routine. The rider's dismount clips and the chocobo's
//!   step, run and fade stages come from those schedulers.
//! * The chocobo is released from its rider and travels along its heading.
//!
//! Without the plugin the mount is removed on the frame the server clears it.
//!
//! Observed on the pinned reference for a rented chocobo only
//! (`docs/mount-dismount-live-observations.json`). Other mounts keep the immediate removal.

use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::{Mount, SceneSnapshot};

#[cfg(not(target_arch = "wasm32"))]
use crate::ffxi_actor_render::FfxiRenderActor;
#[cfg(not(target_arch = "wasm32"))]
use crate::routine_timeline::{enqueue_routine, ActionTarget, ActiveScheduler, RoutineLookup};
use crate::scene::{mount_actor_id, TrackedEntities};
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::snapshot::SceneState;

/// The scheduler both actors carry for a dismount.
#[cfg(not(target_arch = "wasm32"))]
const DEPARTURE_ROUTINE: [u8; 4] = *b"coff";

/// Scheduler opcode whose payload is read as a forward speed in yalms per second.
///
/// The chocobo `coff` carries 12.0 for 72 frames. The reference chocobo covered about
/// 2.8 yalms between two captures 0.171 s apart. The unit is inferred from that one measurement.
#[cfg(not(target_arch = "wasm32"))]
const TRAVEL_OPCODE: u8 = 110;

/// Frames a departure waits for both models before it is dropped.
const MODEL_WAIT_FRAMES: f32 = 30.0;

/// Departure length when a routine names no later stage. The rider's `coff` locks for 180.
#[cfg(not(target_arch = "wasm32"))]
const FALLBACK_END_FRAMES: f32 = 180.0;

/// Presents the chocobo departure. Omit it to remove a mount as soon as the server clears it.
pub struct BaselineMountDeparturePlugin;

/// Systems of [`BaselineMountDeparturePlugin`], in execution order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MountDepartureSet {
    /// Detects dismounts and retires finished departures. Runs before entity sync.
    Track,
    /// Starts the routines once both models exist.
    Start,
    /// Moves and hides departing mounts. Runs after mounts are pinned to riders.
    Present,
}

impl Plugin for BaselineMountDeparturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MountDepartures>()
            .configure_sets(
                Update,
                (
                    MountDepartureSet::Track.before(crate::scene::sync_entities_system),
                    MountDepartureSet::Start.after(crate::scene::sync_entities_system),
                    MountDepartureSet::Present.after(crate::scene::pin_mount_actors_system),
                ),
            )
            .add_systems(
                Update,
                (
                    track_mount_departures.in_set(MountDepartureSet::Track),
                    present_departing_mounts.in_set(MountDepartureSet::Present),
                ),
            );
        // The routines need loaded actor models, which the wasm viewer does not build.
        #[cfg(not(target_arch = "wasm32"))]
        app.configure_sets(
            Update,
            MountDepartureSet::Track
                .before(crate::look_resolver::dispatch_mount_models)
                .before(crate::look_resolver::dispatch_look_driven_models)
                .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
        )
        .add_systems(
            Update,
            start_departure_routines.in_set(MountDepartureSet::Start),
        );
    }
}

/// Forward travel read from the mount's routine.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Travel {
    start: f32,
    end: f32,
    yalms_per_second: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// The routines have not started; the models can still be loading.
    Waiting { frames: f32 },
    Running {
        frame: f32,
        end: f32,
        travel: Option<Travel>,
        /// Frame at which the mount stops drawing.
        hide_at: Option<f32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Departure {
    mount: Mount,
    phase: Phase,
}

/// Riders whose chocobo is leaving, keyed by rider world id.
#[derive(Resource, Debug, Default)]
pub struct MountDepartures {
    by_rider: HashMap<u32, Departure>,
    /// Each rider's mount on the previous frame, for edge detection.
    last_mount: HashMap<u32, Mount>,
}

impl MountDepartures {
    /// Whether `rider_id` has a chocobo that is still leaving.
    pub fn departing(&self, rider_id: u32) -> bool {
        self.by_rider.contains_key(&rider_id)
    }

    /// Starts the departure of `mount` from `rider_id`. It ends by itself.
    pub fn begin(&mut self, rider_id: u32, mount: Mount) {
        self.by_rider.insert(
            rider_id,
            Departure {
                mount,
                phase: Phase::Waiting { frames: 0.0 },
            },
        );
    }

    /// Ends a departure early. The mount actor follows the snapshot again.
    pub fn cancel(&mut self, rider_id: u32) {
        self.by_rider.remove(&rider_id);
    }
}

/// The mount to draw for `entity`: the one it rides, or the one still leaving it.
///
/// Mount actor lifetime and the rider's seated model follow this. Whether the rider sits
/// follows [`SceneSnapshot::mount_of`] alone.
pub fn presented_mount(
    departures: Option<&MountDepartures>,
    snapshot: &SceneSnapshot,
    entity: &kuluu_snapshot::Entity,
) -> Option<Mount> {
    snapshot.mount_of(entity).or_else(|| {
        departures
            .and_then(|d| d.by_rider.get(&entity.id))
            .map(|d| d.mount)
    })
}

fn track_mount_departures(
    time: Res<Time>,
    mut state: ResMut<SceneState>,
    mut departures: ResMut<MountDepartures>,
) {
    let departures = &mut *departures;
    let before = departures.by_rider.len();
    let mut started = false;

    let dt_frames = time.delta_secs() * ROUTINE_FPS;
    departures
        .by_rider
        .retain(|_, departure| match &mut departure.phase {
            Phase::Waiting { frames } => {
                *frames += dt_frames;
                *frames < MODEL_WAIT_FRAMES
            }
            Phase::Running { frame, end, .. } => {
                *frame += dt_frames;
                *frame < *end
            }
        });

    if state.dirty {
        let snapshot = &state.snapshot;
        let mut seen: HashMap<u32, Mount> = HashMap::with_capacity(departures.last_mount.len());
        for entity in &snapshot.entities {
            match snapshot.mount_of(entity) {
                Some(mount) => {
                    // A remount ends the departure; the mount actor is reused.
                    departures.cancel(entity.id);
                    seen.insert(entity.id, mount);
                }
                None => {
                    let left = departures.last_mount.get(&entity.id).copied();
                    if let Some(mount) = left.filter(|mount| mount.is_chocobo()) {
                        departures.begin(entity.id, mount);
                        started = true;
                    }
                }
            }
        }
        let live: std::collections::HashSet<u32> = snapshot.entities.iter().map(|e| e.id).collect();
        departures.by_rider.retain(|id, _| live.contains(id));
        departures.last_mount = seen;
    }

    // Mount lifetime and the rider's model are reconciled on dirty frames only.
    if started || departures.by_rider.len() != before {
        state.dirty = true;
    }
}

/// The travel and the removal frame the mount's own routine names.
#[cfg(not(target_arch = "wasm32"))]
///
/// Reads the authored scheduler: the running copy keeps only the stages the runtime plays.
fn mount_schedule(routine: &ffxi_dat::scheduler::Scheduler) -> (Option<Travel>, Option<f32>) {
    use ffxi_dat::scheduler::StageKind;
    let travel = routine
        .stages
        .iter()
        .find(|t| t.stage.raw_type == TRAVEL_OPCODE)
        .map(|t| Travel {
            start: t.frame as f32,
            end: (t.frame + t.stage.duration_u32()) as f32,
            yalms_per_second: f32::from_le_bytes(t.stage.id),
        })
        .filter(|t| t.yalms_per_second.is_finite());
    // The fade ramp itself is not drawn; the mount stops drawing at the ramp's midpoint.
    let hide_at = routine
        .stages
        .iter()
        .find(|t| t.stage.kind == StageKind::ActorFadeOnCaster)
        .map(|t| t.frame as f32 + t.stage.duration_u32() as f32 * 0.5);
    (travel, hide_at)
}

#[cfg(not(target_arch = "wasm32"))]
fn start_departure_routines(
    mut commands: Commands,
    mut departures: ResMut<MountDepartures>,
    tracked: Res<TrackedEntities>,
    actors: Query<&FfxiRenderActor>,
) {
    for (&rider_id, departure) in departures.by_rider.iter_mut() {
        if !matches!(departure.phase, Phase::Waiting { .. }) {
            continue;
        }
        let mount_id = mount_actor_id(rider_id);
        let (Some(&rider_e), Some(&mount_e)) =
            (tracked.by_id.get(&rider_id), tracked.by_id.get(&mount_id))
        else {
            continue;
        };
        let find = |world_id| actors.iter().find(|a| a.world_id == world_id);
        let (Some(rider), Some(mount)) = (find(rider_id), find(mount_id)) else {
            continue;
        };
        let build = |actor: &FfxiRenderActor| {
            ActiveScheduler::from_routine(
                &RoutineLookup::new().with_actor(actor.routines()),
                &DEPARTURE_ROUTINE,
            )
        };
        let (Some(rider_routine), Some(mount_routine)) = (build(rider), build(mount)) else {
            continue;
        };
        let (travel, hide_at) = mount
            .routines()
            .get(&ffxi_dat::datid::DatId::from_name(&DEPARTURE_ROUTINE))
            .map_or((None, None), mount_schedule);
        let end = rider_routine.end_frame().max(mount_routine.end_frame()) as f32;
        departure.phase = Phase::Running {
            frame: 0.0,
            end: if end > 0.0 { end } else { FALLBACK_END_FRAMES },
            travel,
            hide_at,
        };
        for (entity, actor, routine) in [
            (rider_e, rider, rider_routine),
            (mount_e, mount, mount_routine),
        ] {
            enqueue_routine(&mut commands, entity, routine.with_target(Some(entity)));
            commands
                .entity(entity)
                .try_insert_if_new(actor.action_assets().clone())
                .try_insert_if_new(ActionTarget(None));
        }
    }
}

fn present_departing_mounts(
    time: Res<Time>,
    departures: Res<MountDepartures>,
    tracked: Res<TrackedEntities>,
    mut mounts: Query<(&mut Transform, &mut Visibility), With<WorldEntity>>,
) {
    for (&rider_id, departure) in &departures.by_rider {
        let Phase::Running {
            frame,
            travel,
            hide_at,
            ..
        } = departure.phase
        else {
            continue;
        };
        let Some(&mount_e) = tracked.by_id.get(&mount_actor_id(rider_id)) else {
            continue;
        };
        let Ok((mut transform, mut visibility)) = mounts.get_mut(mount_e) else {
            continue;
        };
        if let Some(travel) = travel.filter(|t| frame >= t.start && frame < t.end) {
            // The entity rotation is `from_rotation_y(-heading)`, so local +X is forward.
            let forward = transform.rotation * Vec3::X;
            transform.translation += forward * travel.yalms_per_second * time.delta_secs();
        }
        if hide_at.is_some_and(|at| frame >= at) && *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::ChocoboColour;
    use std::time::Duration;

    const RIDER: u32 = 7;

    fn rider(mount: Option<Mount>) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: RIDER,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags::default(),
            monstrosity: false,
            costume: None,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<MountDepartures>()
            .add_systems(Update, track_mount_departures);
        app
    }

    fn publish(app: &mut App, mount: Option<Mount>, frames: f32) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities = vec![rider(mount)];
        state.dirty = true;
        step(app, frames);
    }

    fn step(app: &mut App, frames: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(frames / ROUTINE_FPS));
        app.update();
    }

    fn presented(app: &App) -> Option<Mount> {
        let state = app.world().resource::<SceneState>();
        presented_mount(
            Some(app.world().resource::<MountDepartures>()),
            &state.snapshot,
            &state.snapshot.entities[0],
        )
    }

    const CHOCOBO: Mount = Mount::Chocobo {
        colour: ChocoboColour::Yellow,
    };

    #[test]
    fn a_cleared_chocobo_stays_presented_until_the_models_wait_expires() {
        let mut app = app();
        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        assert_eq!(presented(&app), Some(CHOCOBO));
        assert!(app.world().resource::<MountDepartures>().departing(RIDER));

        app.world_mut().resource_mut::<SceneState>().dirty = false;
        step(&mut app, MODEL_WAIT_FRAMES);
        assert_eq!(presented(&app), None);
        assert!(
            app.world().resource::<SceneState>().dirty,
            "the end of a departure must reconcile the mount actor"
        );
    }

    #[test]
    fn a_running_departure_ends_at_its_routine_end() {
        let mut app = app();
        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        app.world_mut()
            .resource_mut::<MountDepartures>()
            .by_rider
            .get_mut(&RIDER)
            .unwrap()
            .phase = Phase::Running {
            frame: 0.0,
            end: 180.0,
            travel: None,
            hide_at: None,
        };
        step(&mut app, 179.0);
        assert_eq!(presented(&app), Some(CHOCOBO));
        step(&mut app, 2.0);
        assert_eq!(presented(&app), None);
    }

    #[test]
    fn other_mounts_and_remounts_present_no_departure() {
        let mut app = app();
        publish(&mut app, Some(Mount::Other { mount_id: 1 }), 1.0);
        publish(&mut app, None, 1.0);
        assert_eq!(presented(&app), None);

        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        publish(&mut app, Some(CHOCOBO), 1.0);
        assert!(!app.world().resource::<MountDepartures>().departing(RIDER));
        assert_eq!(presented(&app), Some(CHOCOBO));
    }

    #[test]
    fn a_rider_that_leaves_view_takes_its_departure_along() {
        let mut app = app();
        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities.clear();
        state.dirty = true;
        step(&mut app, 1.0);
        assert!(!app.world().resource::<MountDepartures>().departing(RIDER));
    }
}
