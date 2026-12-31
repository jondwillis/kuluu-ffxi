//! Resolved motion execution and shared publications, independent of native clip selection.

use bevy::prelude::*;
use ffxi_actor::motion_admission::MotionAdmission;
use ffxi_actor::motion_clock::{
    CappedClockSettings, CappedMotionClock, ClockReadings, MotionTimestamp,
};
use ffxi_actor::motion_frame::{InvalidMotionNode, MotionFrame};
use ffxi_actor::motion_queue::{MotionQueue, QueueError};
use kuluu_snapshot::{Entity as SceneEntity, EntityKind, EntityLook};

pub use crate::npc_presentation_motion::locomotion_for_motion_speed;
pub use kuluu_render_core::motion_clock::{
    ActorMotionSystems, ClockDriverError, MotionPublication, PublicationError, SharedMotionClock,
};

#[derive(Resource, Default)]
pub struct MotionClockReadings {
    pending: Option<ClockReadings>,
}

impl MotionClockReadings {
    /// Keeps an unconsumed boundary set intact when another provider submits too early.
    pub fn submit(&mut self, readings: ClockReadings) -> Result<(), ClockReadings> {
        if self.pending.is_some() {
            return Err(readings);
        }
        self.pending = Some(readings);
        Ok(())
    }
}

#[derive(Resource)]
struct CappedClockDriver {
    clock: CappedMotionClock,
    settings: CappedClockSettings,
}

/// `None` selects external publications. A capped driver requires explicit timestamp readings.
/// Platform pacing and sleep remain outside the render schedule.
#[derive(Default)]
pub struct ActorMotionClockPlugin {
    pub capped: Option<CappedClockSettings>,
    pub initial_timestamp: u32,
}

impl Plugin for ActorMotionClockPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SharedMotionClock::new(self.capped.is_none()))
            .configure_sets(
                Update,
                (
                    ActorMotionSystems::PrepareClock,
                    ActorMotionSystems::Requests,
                    ActorMotionSystems::Pose,
                )
                    .chain(),
            )
            .init_resource::<crate::pose_update_gate::PoseUpdateGate>()
            .add_systems(
                Update,
                (
                    crate::pose_update_gate::apply_animation_frame_rate,
                    crate::pose_update_gate::assign_pose_phases,
                )
                    .chain()
                    .in_set(ActorMotionSystems::PrepareClock)
                    .before(crate::ffxi_actor_render::tick_ffxi_render_actors)
                    .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
            );
        if let Some(settings) = self.capped {
            app.insert_resource(CappedClockDriver {
                clock: CappedMotionClock::new(MotionTimestamp(self.initial_timestamp)),
                settings,
            })
            .init_resource::<MotionClockReadings>()
            .add_systems(
                Update,
                prepare_clock
                    .in_set(ActorMotionSystems::PrepareClock)
                    .before(crate::ffxi_actor_render::tick_ffxi_render_actors)
                    .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
            );
        }
    }
}

/// Reads one monotonic millisecond timestamp per frame for the capped driver, the default original
/// timer contract in `docs/original-capped-clock-observations.json`. The counter starts when the
/// plugin builds, so the driver's initial timestamp of zero is the same instant.
/// A frame shorter than the divisor's sixtieths of a second publishes nothing; the original pacer
/// waits there instead. A later frame publishes at the boundary where that wait would end, from
/// [`CappedMotionClock::paced_boundary`], so the clock runs at the original pacer's rate. Requires
/// `ActorMotionClockPlugin` with capped settings.
pub struct PlatformMotionClockPlugin;

#[derive(Resource)]
struct PlatformClockOrigin(std::time::Instant);

impl Plugin for PlatformMotionClockPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PlatformClockOrigin(std::time::Instant::now()))
            .add_systems(
                Update,
                submit_platform_readings
                    .in_set(ActorMotionSystems::PrepareClock)
                    .before(prepare_clock),
            );
    }

    fn finish(&self, app: &mut App) {
        assert!(
            app.world().contains_resource::<CappedClockDriver>(),
            "PlatformMotionClockPlugin requires ActorMotionClockPlugin with capped settings"
        );
    }
}

fn submit_platform_readings(
    origin: Res<PlatformClockOrigin>,
    driver: Res<CappedClockDriver>,
    mut readings: ResMut<MotionClockReadings>,
) {
    // The original counter is 32 bits wide; truncation is its unsigned rollover.
    let host = MotionTimestamp(origin.0.elapsed().as_millis() as u32);
    // A host frame inside the paced step publishes nothing, as the original pacer still waits.
    // Invalid settings submit the host time, so the publication records the error.
    let now = match driver.clock.paced_boundary(host, driver.settings) {
        Ok(Some(boundary)) => boundary,
        Ok(None) => return,
        Err(_) => host,
    };
    let _ = readings.submit(ClockReadings {
        sample: now,
        budget: now,
        reset: now,
    });
}

fn prepare_clock(
    mut driver: ResMut<CappedClockDriver>,
    mut input: ResMut<MotionClockReadings>,
    mut shared: ResMut<SharedMotionClock>,
) {
    let Some(readings) = input.pending.take() else {
        return;
    };
    let settings = driver.settings;
    match driver.clock.publish(readings, settings) {
        Ok(frame) => {
            if let Err(error) = shared.publish(frame) {
                shared.record_error(ClockDriverError::Publication(error));
            }
        }
        Err(error) => shared.record_error(ClockDriverError::Timing(error)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedMotionError {
    MissingClock,
    Queue(QueueError),
    Frame(InvalidMotionNode),
}

pub(crate) struct PreparedActorMotion {
    pub(crate) queue: MotionQueue,
    pub(crate) frame: MotionFrame,
    admission: MotionAdmission,
    last_publication: Option<u64>,
    pub(crate) clocks_allowed: bool,
}

impl PreparedActorMotion {
    pub(crate) fn new(admission: MotionAdmission) -> Self {
        Self {
            queue: MotionQueue::default(),
            frame: MotionFrame::default(),
            admission,
            last_publication: None,
            clocks_allowed: true,
        }
    }
    pub(crate) fn reset(&mut self) {
        self.queue.reset();
        self.frame = MotionFrame::default();
        self.last_publication = None;
        self.clocks_allowed = true;
    }
    pub(crate) fn prepare(
        &mut self,
        publication: Option<MotionPublication>,
    ) -> Result<(), PreparedMotionError> {
        let result = match publication {
            Some(publication) if self.last_publication != Some(publication.sequence) => {
                self.last_publication = Some(publication.sequence);
                self.queue
                    .update(publication.frame.delta, self.clocks_allowed)
                    .map_err(PreparedMotionError::Queue)
            }
            Some(_) => Ok(()),
            None => Err(PreparedMotionError::MissingClock),
        };
        self.queue
            .sample(&self.admission, &mut self.frame)
            .map_err(PreparedMotionError::Frame)?;
        result
    }
}

pub use crate::npc_presentation_motion::MAX_MOTION_SPEED;

/// Motion speed of the input-driven local player, who moves at its packet speed.
///
/// A held move input contributes one full run, or one third under the walk toggle. A positive
/// packet speed scales that by `speed / speed_base`, so a speed effect changes the stride rate with
/// the ground speed. A zero packet speed, such as Bind, leaves the input's motion speed unscaled; the
/// legs keep cycling at the authored rate while the actor stays in place. A zero base carries no
/// authored rate, so it leaves the speed unscaled too.
pub fn self_motion_speed(packet_speed: u8, speed_base: u8, walking: bool) -> f32 {
    let input = if walking {
        kuluu_snapshot::speed::WALK_SPEED_SCALE
    } else {
        1.0
    };
    let ratio = if packet_speed == 0 || speed_base == 0 {
        1.0
    } else {
        f32::from(packet_speed) / f32::from(speed_base)
    };
    (input * ratio).min(MAX_MOTION_SPEED)
}

/// Motion speed of an actor seen moving, from its measured ground speed in yalms per second.
/// `None` for a zero base, which carries no authored rate.
pub fn observed_motion_speed(ground_speed_yps: f32, speed_base: u8) -> Option<f32> {
    (speed_base != 0).then(|| {
        motion_speed_over(
            ground_speed_yps,
            f32::from(speed_base) * kuluu_snapshot::speed::SPEED_TO_YPS,
        )
    })
}

/// The most motion speed that another player in monster form takes from its seen ground travel,
/// when its packet speed is a walk. Kuluu keeps one walk clip there by choice: a monipulator walks
/// at half its animation base, the walk and run boundary, where the pulse of the drawn speed between
/// two reports swaps the clips (docs/monipulator-walk-root-help-name-aspect-paired-observations-survey-b64a-w136-20261228.json).
/// Any other player has no limit, as in the reference, which swaps the clips at that boundary
/// (docs/charts/movement-player-gait-speed.md).
pub fn monster_form_walk_limit(entity: &SceneEntity) -> Option<f32> {
    let monster_form = entity.kind == EntityKind::Pc
        && entity.mount.is_none()
        && (entity.monstrosity || matches!(entity.look, Some(EntityLook::Standard { .. })));
    if !monster_form || entity.speed == 0 || entity.speed_base == 0 {
        return None;
    }
    let ratio = f32::from(entity.speed) / f32::from(entity.speed_base);
    (ratio <= crate::npc_presentation_motion::WALK_MOTION_SPEED_LIMIT).then_some(ratio)
}

/// The share of its event context's animation speed that an actor takes while the event runs
/// (docs/event-op-91-actor-speed-implement-084c-w76-20261224.json).
const EVENT_ACTOR_SPEED_SCALE: f32 = 0.8;

/// The animation speed, in yalms per second, of an event-moved actor that no 0x91 command paced
/// and whose entity carries no base speed
/// (docs/event36-actor-clip-sequences-paired-implement-084c-w182-20261224.json).
pub const DEFAULT_EVENT_ANIMATION_SPEED_YPS: f32 = 5.0;

/// The animation speed of an actor that a 0x91 command did not pace: its entity's base speed when
/// the event moves it, or none when it does not or when input drives it. The reference event setup
/// takes that speed from the entity, and keeps 5.0 only without one (retail FFXiMain 30261102_0,
/// 0x100BCDD0; docs/charts/npc-event-actor-run-rate.md). The movement type of the model takes no
/// part. The reference runs the Flying model 2702 and the Sliding model 277 of zone 261
/// event 36 at 4 yalms per second
/// (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
pub fn default_event_animation_speed(
    moved_by_event: bool,
    input_driven: bool,
    speed_base: u8,
) -> Option<f32> {
    let base = if speed_base == 0 {
        DEFAULT_EVENT_ANIMATION_SPEED_YPS
    } else {
        f32::from(speed_base) * kuluu_snapshot::speed::SPEED_TO_YPS
    };
    (moved_by_event && !input_driven).then_some(base)
}

/// Whether an event-moved actor travels fast enough to walk. The reference walks from a drawn step
/// of 0.01 yalm in a 1/30 s frame, and stands through smaller steps
/// (docs/event36-gesture-handover-static-implement-084c-w189-20261224.json).
pub fn event_move_walks(ground_speed_yps: f32) -> bool {
    const LEAST_WALK_SPEED_YPS: f32 = 0.3;
    ground_speed_yps >= LEAST_WALK_SPEED_YPS
}

/// Motion speed of an actor whose event set its animation speed, in yalms per second, which must be
/// positive. The paired run clip rates of both walks fit this
/// (docs/event-vm-batch3-check-implement-084c-w96-20261224.json).
pub fn event_motion_speed(ground_speed_yps: f32, animation_speed_yps: f32) -> f32 {
    motion_speed_over(
        ground_speed_yps,
        animation_speed_yps * EVENT_ACTOR_SPEED_SCALE,
    )
}

/// Motion speed over an animation speed given in yalms per second, which must be positive.
pub fn motion_speed_over(ground_speed_yps: f32, animation_speed_yps: f32) -> f32 {
    (ground_speed_yps.max(0.0) / animation_speed_yps).min(MAX_MOTION_SPEED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npc_presentation_motion::LocomotionGait;

    #[test]
    fn a_walking_packet_speed_limits_only_a_player_in_monster_form() {
        let mut player = crate::scene::tests::pc_entity(1, false);
        let limit = |player: &mut SceneEntity, speed, speed_base| {
            (player.speed, player.speed_base) = (speed, speed_base);
            monster_form_walk_limit(player)
        };
        player.look = Some(EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        });
        assert_eq!(limit(&mut player, 25, 50), None);
        player.look = Some(EntityLook::Standard { modelid: 269 });
        assert_eq!(limit(&mut player, 50, 100), Some(0.5));
        assert_eq!(limit(&mut player, 12, 50), Some(0.24));
        assert_eq!(limit(&mut player, 75, 100), None);
        assert_eq!(limit(&mut player, 0, 50), None);
        assert_eq!(limit(&mut player, 50, 0), None);
    }

    /// Zone 261 event 36 after 0x91 sets 10.0: the reference covers 7.25 yalms per second while
    /// its run clip plays at 27.10 of its 30 nominal frames per second.
    #[test]
    fn an_animation_speed_paces_the_clip_from_the_ground_speed() {
        let (gait, rate) = locomotion_for_motion_speed(event_motion_speed(7.25, 10.0));
        assert_eq!(gait, LocomotionGait::Run);
        assert!((rate * 30.0 - 27.10).abs() < 0.15, "{rate}");
    }

    /// Zone 261 event 36, no 0x91: actor 17846782 covers 3.89 yalms per second and actor 17846781
    /// covers 1.27. The reference plays run0 at rate 1.0 and wlk0 at rate 0.97.
    #[test]
    fn an_unpaced_event_walk_uses_the_default_animation_speed() {
        for (ground, gait, rate) in [
            (3.89, LocomotionGait::Run, 1.0),
            (1.27, LocomotionGait::Walk, 0.97),
        ] {
            let (picked, played) = locomotion_for_motion_speed(event_motion_speed(
                ground,
                DEFAULT_EVENT_ANIMATION_SPEED_YPS,
            ));
            assert_eq!(picked, gait, "{ground}");
            assert!((played - rate).abs() < 0.04, "{ground}: {played}");
        }
    }

    #[test]
    fn an_unpaced_event_actor_takes_its_own_base_speed() {
        assert_eq!(default_event_animation_speed(true, false, 40), Some(4.0));
        assert_eq!(default_event_animation_speed(true, false, 100), Some(10.0));
        assert_eq!(
            default_event_animation_speed(true, false, 0),
            Some(DEFAULT_EVENT_ANIMATION_SPEED_YPS)
        );
        assert_eq!(default_event_animation_speed(false, false, 40), None);
        assert_eq!(default_event_animation_speed(true, true, 40), None);
    }

    /// Zone 261 event 36: actor 17846781 keeps abw0 through a 0.2 yalm/s move at 397 s and leaves
    /// idle for a 1.3 yalm/s walk at 381 s.
    #[test]
    fn a_slow_event_move_does_not_walk() {
        assert!(!event_move_walks(0.2));
        assert!(event_move_walks(1.27));
    }

    #[test]
    fn an_actor_without_an_animation_speed_keeps_its_full_speed_base() {
        assert_eq!(observed_motion_speed(7.25, 50), Some(1.45));
    }

    #[test]
    fn base_speed_runs_at_the_authored_rate() {
        let speed = self_motion_speed(50, 50, false);
        assert_eq!(speed, 1.0);
        assert_eq!(
            locomotion_for_motion_speed(speed),
            (LocomotionGait::Run, 1.0)
        );
    }

    #[test]
    fn faster_packet_speed_raises_the_run_rate() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(75, 50, false));
        assert_eq!(gait, LocomotionGait::Run);
        assert!((rate - 1.5).abs() < 1e-6);
    }

    #[test]
    fn half_speed_switches_to_a_fast_walk() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(25, 50, false));
        assert_eq!(gait, LocomotionGait::Walk);
        assert!((rate - 1.5).abs() < 1e-6);
    }

    #[test]
    fn just_above_half_speed_runs() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(26, 50, false));
        assert_eq!(gait, LocomotionGait::Run);
        assert!((rate - 0.52).abs() < 1e-6);
    }

    #[test]
    fn walk_toggle_walks_at_the_speed_ratio() {
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(50, 50, true));
        assert_eq!(gait, LocomotionGait::Walk);
        assert!((rate - 1.0).abs() < 1e-6);
        let (gait, rate) = locomotion_for_motion_speed(self_motion_speed(75, 50, true));
        assert_eq!(gait, LocomotionGait::Walk);
        assert!((rate - 1.5).abs() < 1e-6);
    }

    #[test]
    fn zero_packet_speed_keeps_the_input_rate() {
        assert_eq!(self_motion_speed(0, 50, false), 1.0);
        assert_eq!(self_motion_speed(50, 0, false), 1.0);
    }

    #[test]
    fn motion_speed_is_capped() {
        assert_eq!(self_motion_speed(255, 50, false), MAX_MOTION_SPEED);
        assert_eq!(observed_motion_speed(40.0, 50), Some(MAX_MOTION_SPEED));
    }

    #[test]
    fn observed_speed_is_relative_to_the_base() {
        assert_eq!(observed_motion_speed(5.0, 50), Some(1.0));
        assert_eq!(observed_motion_speed(7.5, 50), Some(1.5));
        assert_eq!(observed_motion_speed(5.0, 0), None);
        assert_eq!(observed_motion_speed(-1.0, 50), Some(0.0));
    }

    #[test]
    fn stopped_actor_idles_at_the_authored_rate() {
        assert_eq!(
            locomotion_for_motion_speed(0.0),
            (LocomotionGait::Idle, 1.0)
        );
        assert_eq!(
            locomotion_for_motion_speed(0.0001),
            (LocomotionGait::Idle, 1.0)
        );
    }
}
