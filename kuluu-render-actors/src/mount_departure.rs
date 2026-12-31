//! Departure of a chocobo or another mount after a dismount.
//!
//! [`BaselineMountDeparturePlugin`] owns the interval between the server clearing a rider's
//! mount and the mount leaving the scene. During it:
//!
//! * The mount actor and the rider's seated model stay loaded ([`presented_mount`]).
//! * Both actors run their own `coff` routine. The rider's dismount clips and the mount's
//!   step, run and fade stages come from those schedulers. A rider has one `coff` for a chocobo
//!   and one for the other mounts, which has no clips.
//! * The rider of another mount is invisible at the start, and its `coff` fades it in.
//! * The mount is released from its rider and travels along its heading. It fades out over
//!   the actor fade stage of its routine and then stops drawing.
//! * The rider keeps its mounted anchor height, for the nameplate and target arrow, until its
//!   own routine ends ([`MountDepartures::rider_raised`];
//!   `docs/mount-nameplate-movement-readings-implement-084c-w543-20261225.json`).
//!
//! A remount, a zone change or the rider leaving view ends the departure at once. A death does
//! not; the departure still ends with its routines.
//!
//! Without the plugin the mount is removed, and the anchor lowers, on the frame the server
//! clears the mount.
//!
//! Observed on the pinned reference for a rented chocobo
//! (`docs/mount-dismount-live-observations.json`). The other mounts follow a static read
//! (docs/charts/effects-stages-and-commands-ignored.md, "Push"). A mount of an event goes with
//! its event.

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;

use bevy::prelude::*;
use kuluu_snapshot::{Mount, SceneSnapshot};

#[cfg(not(target_arch = "wasm32"))]
use crate::actor_arrival::{ActorArrivalSystems, WholeActorFade, WholeActorFadeKind};
#[cfg(not(target_arch = "wasm32"))]
use crate::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot};
#[cfg(not(target_arch = "wasm32"))]
use crate::routine_colour::RoutineActorColour;
#[cfg(not(target_arch = "wasm32"))]
use crate::routine_timeline::{enqueue_routine, ActionTarget, ActiveScheduler, RoutineLookup};
use crate::scene::{mount_actor_id, mount_actor_rider, TrackedEntities};
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::snapshot::SceneState;

/// The scheduler both actors carry for a dismount.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const DEPARTURE_ROUTINE: [u8; 4] = *b"coff";

/// Scheduler opcode whose payload is read as a forward speed in yalms per second.
///
/// The chocobo `coff` carries 12.0 for 72 frames, and the other mounts 10.0. The reference
/// chocobo covered about 2.8 yalms between two captures 0.171 s apart. The unit is inferred from
/// that one measurement.
#[cfg(not(target_arch = "wasm32"))]
const TRAVEL_OPCODE: u8 = 110;

/// Frames a departure waits for both models before it is dropped.
const MODEL_WAIT_FRAMES: f32 = 30.0;

/// Departure length when a routine names no later stage. The rider's chocobo `coff` locks for 180.
#[cfg(not(target_arch = "wasm32"))]
const FALLBACK_END_FRAMES: f32 = 180.0;

/// Presents the mount departure. Omit it to remove a mount as soon as the server clears it.
pub struct BaselineMountDeparturePlugin;

/// Systems of [`BaselineMountDeparturePlugin`], in execution order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MountDepartureSet {
    /// Detects dismounts and retires finished departures. Runs before entity sync.
    Track,
    /// Starts the routines once both models exist.
    Start,
    /// Moves, fades and hides departing mounts. Runs after mounts are pinned to riders.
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
            (
                start_departure_routines.in_set(MountDepartureSet::Start),
                // After the arrival owner, so an arrival fade on a mount that just published
                // its look does not replace the departure fade.
                fade_departing_mounts
                    .in_set(MountDepartureSet::Present)
                    .after(ActorArrivalSystems),
            ),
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

/// The actor fade stage of the mount's routine, in routine frames.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fade {
    start: f32,
    frames: u32,
}

impl Fade {
    fn end(self) -> f32 {
        self.start + self.frames as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// The routines have not started; the models can still be loading.
    Waiting { frames: f32 },
    Running {
        frame: f32,
        end: f32,
        /// Frame at which the rider's own routine ends.
        rider_end: f32,
        travel: Option<Travel>,
        /// The mount stops drawing when this ramp ends.
        fade: Option<Fade>,
    },
}

impl Phase {
    fn rider_raised(self) -> bool {
        match self {
            Self::Waiting { .. } => true,
            Self::Running {
                frame, rider_end, ..
            } => frame < rider_end,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Departure {
    mount: Mount,
    phase: Phase,
}

/// Riders whose mount is leaving, keyed by rider world id.
#[derive(Resource, Debug, Default)]
pub struct MountDepartures {
    by_rider: HashMap<u32, Departure>,
    /// Each rider's mount on the previous frame, for edge detection.
    last_mount: HashMap<u32, Mount>,
    /// The zone of the previous snapshot.
    zone: Option<Option<u32>>,
}

impl MountDepartures {
    /// Whether `rider_id` has a mount that is still leaving.
    pub fn departing(&self, rider_id: u32) -> bool {
        self.by_rider.contains_key(&rider_id)
    }

    /// Whether what is anchored on `rider_id` stays at mounted height although the server has
    /// cleared its mount: from the dismount until the rider's routine ends.
    pub fn rider_raised(&self, rider_id: u32) -> bool {
        self.by_rider
            .get(&rider_id)
            .is_some_and(|departure| departure.phase.rider_raised())
    }

    fn raised_riders(&self) -> usize {
        self.by_rider
            .values()
            .filter(|departure| departure.phase.rider_raised())
            .count()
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
    let raised_before = departures.raised_riders();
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
        // A rider's mount state in one zone says nothing about a dismount in the next.
        let zone = kuluu_render_core::snapshot::effective_zone_file_id(snapshot);
        if departures
            .zone
            .replace(zone)
            .is_some_and(|previous| previous != zone)
        {
            departures.by_rider.clear();
            departures.last_mount.clear();
        }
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
                    // Only a server dismount plays the departure. The chocobo
                    // of an event goes with its event.
                    let of_server = |mount: &Mount| !matches!(mount, Mount::EventChocobo { .. });
                    if let Some(mount) = left.filter(of_server) {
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

    // Mount lifetime, the rider's model and its anchor height are reconciled on dirty frames only.
    if started || departures.by_rider.len() != before || departures.raised_riders() != raised_before
    {
        state.dirty = true;
    }
}

/// The travel and the actor fade that a `coff` routine names.
///
/// Reads the authored scheduler: the running copy keeps only the stages the runtime plays.
#[cfg(not(target_arch = "wasm32"))]
fn mount_schedule(routine: &ffxi_dat::scheduler::Scheduler) -> (Option<Travel>, Option<Fade>) {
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
    let fade = routine
        .stages
        .iter()
        .find(|t| t.stage.kind == StageKind::ActorFadeOnCaster)
        .map(|t| Fade {
            start: t.frame as f32,
            frames: t.stage.duration_u32(),
        });
    (travel, fade)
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
        let own_dismount = rider
            .mount_dismount()
            .filter(|_| matches!(departure.mount, Mount::Other { .. }));
        let build =
            |lookup: RoutineLookup| ActiveScheduler::from_routine(&lookup, &DEPARTURE_ROUTINE);
        let (Some(rider_routine), Some(mount_routine)) = (
            build(
                RoutineLookup::new()
                    .with_dat(own_dismount.map_or(&[][..], std::slice::from_ref))
                    .with_actor(rider.routines()),
            ),
            build(RoutineLookup::new().with_actor(mount.routines())),
        ) else {
            continue;
        };
        // Without the fade stage nothing would show the rider again.
        if own_dismount.is_some_and(|routine| mount_schedule(routine).1.is_some()) {
            commands
                .entity(rider_e)
                .try_insert(RoutineActorColour::transparent());
        }
        let (travel, fade) = mount
            .routines()
            .get(&ffxi_dat::datid::DatId::from_name(&DEPARTURE_ROUTINE))
            .map_or((None, None), mount_schedule);
        let rider_end = rider_routine.end_frame();
        let end = rider_end.max(mount_routine.end_frame()) as f32;
        departure.phase = Phase::Running {
            frame: 0.0,
            end: if end > 0.0 { end } else { FALLBACK_END_FRAMES },
            rider_end: rider_end as f32,
            travel,
            fade,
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

/// On a mount that this plugin hid at the end of its fade. A mount hidden by another owner has none.
#[derive(Component)]
struct HiddenByDeparture;

fn present_departing_mounts(
    mut commands: Commands,
    time: Res<Time>,
    departures: Res<MountDepartures>,
    tracked: Res<TrackedEntities>,
    mut mounts: Query<(&mut Transform, &mut Visibility), With<WorldEntity>>,
    hidden: Query<(Entity, &WorldEntity), With<HiddenByDeparture>>,
) {
    // A remount reuses the actor that the departure hid.
    for (mount_e, owner) in &hidden {
        if mount_actor_rider(owner.id).is_some_and(|rider| departures.departing(rider)) {
            continue;
        }
        if let Ok((_, mut visibility)) = mounts.get_mut(mount_e) {
            visibility.set_if_neq(Visibility::default());
        }
        commands.entity(mount_e).try_remove::<HiddenByDeparture>();
    }
    for (&rider_id, departure) in &departures.by_rider {
        let Phase::Running {
            frame,
            travel,
            fade,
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
        if fade.is_some_and(|fade| frame >= fade.end()) && *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
            commands.entity(mount_e).try_insert(HiddenByDeparture);
        }
    }
}

/// Puts the routine's actor fade on each departing mount, and takes it off a mount that is no
/// longer leaving, so a remounted chocobo draws opaque.
#[cfg(not(target_arch = "wasm32"))]
fn fade_departing_mounts(
    mut commands: Commands,
    departures: Res<MountDepartures>,
    tracked: Res<TrackedEntities>,
    mounts: Query<(&FfxiRenderRoot, Option<&WholeActorFade>)>,
    faded: Query<(Entity, &WholeActorFade)>,
) {
    let mut fading = HashSet::new();
    for (&rider_id, departure) in &departures.by_rider {
        let Phase::Running {
            frame,
            fade: Some(fade),
            ..
        } = departure.phase
        else {
            continue;
        };
        let Some(&mount_e) = tracked.by_id.get(&mount_actor_id(rider_id)) else {
            continue;
        };
        if frame < fade.start {
            continue;
        }
        fading.insert(mount_e);
        let Ok((root, current)) = mounts.get(mount_e) else {
            continue;
        };
        let kind = WholeActorFadeKind::Dismissal {
            frames: fade.frames,
        };
        if current.is_some_and(|c| c.kind == kind && c.actor_root == root.0) {
            continue;
        }
        commands.entity(mount_e).try_insert(WholeActorFade {
            elapsed: (frame - fade.start) / ROUTINE_FPS,
            actor_root: root.0,
            kind,
        });
    }
    for (entity, fade) in &faded {
        if matches!(fade.kind, WholeActorFadeKind::Dismissal { .. }) && !fading.contains(&entity) {
            commands.entity(entity).try_remove::<WholeActorFade>();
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
            monster_name: None,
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
            rider_end: 180.0,
            travel: None,
            fade: None,
        };
        step(&mut app, 179.0);
        assert_eq!(presented(&app), Some(CHOCOBO));
        step(&mut app, 2.0);
        assert_eq!(presented(&app), None);
    }

    #[test]
    fn every_server_mount_departs_and_an_event_mount_and_a_remount_do_not() {
        let mut app = app();
        let raptor = Mount::Other { mount_id: 1 };
        publish(&mut app, Some(raptor), 1.0);
        publish(&mut app, None, 1.0);
        assert_eq!(presented(&app), Some(raptor));

        let mut app = self::app();
        let event_chocobo = Mount::EventChocobo {
            race: 33,
            models: [0; 5],
        };
        publish(&mut app, Some(event_chocobo), 1.0);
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

    const MOUNT_FADE: Fade = Fade {
        start: 150.0,
        frames: 12,
    };

    fn run(app: &mut App, end: f32, rider_end: f32) {
        app.world_mut()
            .resource_mut::<MountDepartures>()
            .by_rider
            .get_mut(&RIDER)
            .expect("a departure")
            .phase = Phase::Running {
            frame: 0.0,
            end,
            rider_end,
            travel: None,
            fade: Some(MOUNT_FADE),
        };
    }

    fn dismounted() -> App {
        let mut app = app();
        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        app
    }

    fn raised(app: &App) -> bool {
        app.world()
            .resource::<MountDepartures>()
            .rider_raised(RIDER)
    }

    fn quiet_step(app: &mut App, frames: f32) {
        app.world_mut().resource_mut::<SceneState>().dirty = false;
        step(app, frames);
    }

    #[test]
    fn the_rider_stays_raised_until_its_own_routine_ends() {
        let mut app = dismounted();
        assert!(raised(&app), "the routines have not started yet");
        run(&mut app, 200.0, 180.0);
        quiet_step(&mut app, 179.0);
        assert!(raised(&app));
        assert!(!app.world().resource::<SceneState>().dirty);
        quiet_step(&mut app, 2.0);
        assert!(!raised(&app));
        assert!(app.world().resource::<MountDepartures>().departing(RIDER));
        assert!(
            app.world().resource::<SceneState>().dirty,
            "the anchor height is reconciled on a dirty frame"
        );
    }

    #[test]
    fn a_remount_a_despawn_and_a_zone_change_drop_the_departure() {
        let mut app = dismounted();
        run(&mut app, 180.0, 180.0);
        publish(&mut app, Some(CHOCOBO), 1.0);
        assert!(!raised(&app));

        let mut app = dismounted();
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities.clear();
        state.dirty = true;
        step(&mut app, 1.0);
        assert!(!raised(&app));

        let mut app = app_in_zone(235);
        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(230);
        publish(&mut app, None, 1.0);
        assert!(!raised(&app));
        assert_eq!(presented(&app), None);
    }

    fn app_in_zone(zone_id: u16) -> App {
        let mut app = app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(zone_id);
        app
    }

    #[test]
    fn a_mount_cleared_by_a_zone_change_starts_no_departure() {
        let mut app = app_in_zone(235);
        publish(&mut app, Some(CHOCOBO), 1.0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(230);
        publish(&mut app, None, 1.0);
        assert_eq!(presented(&app), None);
        assert!(!raised(&app));
    }

    #[test]
    fn a_death_does_not_outlast_the_routine() {
        let mut app = dismounted();
        run(&mut app, 180.0, 180.0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .hp_pct = Some(0);
        app.world_mut().resource_mut::<SceneState>().dirty = true;
        step(&mut app, 181.0);
        assert!(!raised(&app));
        assert_eq!(presented(&app), None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fade_app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<MountDepartures>()
            .init_resource::<TrackedEntities>()
            .add_systems(
                Update,
                (
                    track_mount_departures,
                    present_departing_mounts,
                    fade_departing_mounts,
                )
                    .chain(),
            );
        let root = app.world_mut().spawn_empty().id();
        let mount = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: mount_actor_id(RIDER),
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
                Visibility::default(),
                FfxiRenderRoot(root),
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(mount_actor_id(RIDER), mount);
        publish(&mut app, Some(CHOCOBO), 1.0);
        publish(&mut app, None, 1.0);
        run(&mut app, 180.0, 180.0);
        (app, mount, root)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_mount_takes_the_routine_fade_and_hides_when_it_ends() {
        let (mut app, mount, root) = fade_app();
        step(&mut app, 149.0);
        assert!(app.world().get::<WholeActorFade>(mount).is_none());

        step(&mut app, 4.0);
        let fade = *app.world().get::<WholeActorFade>(mount).expect("fading");
        assert_eq!(fade.kind, WholeActorFadeKind::Dismissal { frames: 12 });
        assert_eq!(fade.actor_root, root);
        assert!((fade.elapsed - 3.0 / ROUTINE_FPS).abs() < 1e-4);
        assert_eq!(
            app.world().get::<Visibility>(mount),
            Some(&Visibility::default())
        );

        step(&mut app, 10.0);
        assert_eq!(
            app.world().get::<Visibility>(mount),
            Some(&Visibility::Hidden)
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_remount_takes_the_departure_fade_off_the_mount() {
        let (mut app, mount, _) = fade_app();
        step(&mut app, 155.0);
        assert!(app.world().get::<WholeActorFade>(mount).is_some());
        publish(&mut app, Some(CHOCOBO), 1.0);
        assert!(app.world().get::<WholeActorFade>(mount).is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_remount_shows_only_a_mount_that_the_departure_hid() {
        let (mut app, mount, _) = fade_app();
        step(&mut app, 165.0);
        assert_eq!(
            app.world().get::<Visibility>(mount),
            Some(&Visibility::Hidden)
        );
        publish(&mut app, Some(CHOCOBO), 1.0);
        assert_eq!(
            app.world().get::<Visibility>(mount),
            Some(&Visibility::default())
        );

        app.world_mut().entity_mut(mount).insert(Visibility::Hidden);
        publish(&mut app, Some(CHOCOBO), 1.0);
        assert_eq!(
            app.world().get::<Visibility>(mount),
            Some(&Visibility::Hidden)
        );
    }
}
