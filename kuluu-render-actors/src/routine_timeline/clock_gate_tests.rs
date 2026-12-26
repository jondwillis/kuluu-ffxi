use std::time::Duration;

use ffxi_dat::scheduler::SCHEDULER_HEADER_LEN;
use kuluu_render_core::vana_time::{ClockHoldOrigin, EARTH_SECS_PER_VANA_HOUR};

use super::*;

const CLOCK_GATE: u8 = 0x52;
const PARTICLE: u8 = 0x02;
const CALL: u8 = 0x03;
const TIM1: [u8; 4] = *b"tim1";
// The Mount Zhayolm crater routine `tim1` opens for the first minute of each day.
const FIRST_MINUTE: [i32; 4] = [0, 3_600, 3_600, 3_600];
const SECOND_HOUR: [i32; 4] = [216_000, 219_600, 3_600, 3_600];
const DAY: u64 = 24;

struct Routine(Vec<u8>);

impl Routine {
    fn new() -> Self {
        Self(vec![0; SCHEDULER_HEADER_LEN]).record(0x01, 0, &[])
    }

    fn record(mut self, opcode: u8, delay: i16, payload: &[u8]) -> Self {
        self.0.extend([opcode, 2 + (payload.len() / 4) as u8, 0, 0]);
        self.0.extend(delay.to_le_bytes());
        self.0.extend([0, 0]);
        self.0.extend(payload);
        self
    }

    fn gate(self, delay: i16, window: [i32; 4]) -> Self {
        let payload: Vec<u8> = window.iter().flat_map(|word| word.to_le_bytes()).collect();
        self.record(CLOCK_GATE, delay, &payload)
    }

    fn particle(self, delay: i16, id: &[u8; 4]) -> Self {
        self.record(PARTICLE, delay, id)
    }

    fn build(self, name: &[u8; 4]) -> Scheduler {
        Scheduler::parse(*name, &self.record(0x00, 0, &[]).0).expect("the routine parses")
    }
}

/// One entity that runs routine `root` of `routines`, with the game clock held by the test.
struct Stage {
    app: App,
    actor: Entity,
}

impl Stage {
    fn new(routines: &[Scheduler], root: &[u8; 4]) -> Self {
        let routine = ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(routines), root)
            .expect("the routine flattens")
            .looping();
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(Update, tick_active_schedulers);
        let actor = app.world_mut().spawn(ActiveSchedulers::one(routine)).id();
        Self { app, actor }
    }

    /// Holds the clock at `hour` hours after a midnight, runs `secs` seconds of routine time,
    /// and returns the generators that started.
    fn run(&mut self, hour: u64, secs: u32) -> Vec<[u8; 4]> {
        let midnight = kuluu_render_core::vana_time::EARTH_EPOCH_UNIX;
        self.app.insert_resource(VanaClock::frozen_at_unix(
            midnight + hour * EARTH_SECS_PER_VANA_HOUR,
            ClockHoldOrigin::DebugRow,
        ));
        let mut started = Vec::new();
        for _ in 0..secs * 10 {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(100));
            self.app.update();
            started.extend(
                self.app
                    .world_mut()
                    .resource_mut::<Messages<SchedulerStageEvent>>()
                    .drain()
                    .filter(|ev| ev.stage.stage.kind == StageKind::Particle)
                    .map(|ev| ev.stage.stage.id),
            );
        }
        started
    }

    fn running(&self) -> Vec<[u8; 4]> {
        self.app
            .world()
            .get::<ActiveSchedulers>(self.actor)
            .map(|scheds| scheds.routine_names().collect())
            .unwrap_or_default()
    }
}

#[test]
fn a_gated_routine_starts_nothing_until_the_clock_opens_it() {
    let tim1 = Routine::new().gate(5, FIRST_MINUTE).particle(0, b"bks1");
    let mut stage = Stage::new(&[tim1.build(&TIM1)], &TIM1);
    assert!(stage.run(19, 120).is_empty(), "the window is hours away");
    assert!(stage.run(23, 60).is_empty());
    assert_eq!(stage.running(), [TIM1], "the routine waits at its gate");

    assert_eq!(stage.run(DAY, 1), [*b"bks1"]);
    assert_eq!(
        stage.running(),
        [TIM1, TIM1],
        "the pass is an entry of its own"
    );
    assert!(stage.run(DAY, 60).is_empty(), "one pass for one opening");
    assert_eq!(stage.running(), [TIM1], "the pass ended and the gate holds");
    assert!(stage.run(DAY + 12, 60).is_empty());
    assert_eq!(stage.run(2 * DAY, 10), [*b"bks1"]);
}

#[test]
fn a_gate_without_a_game_clock_stays_shut() {
    let tim1 = Routine::new().gate(0, FIRST_MINUTE).particle(0, b"bks1");
    let mut stage = Stage::new(&[tim1.build(&TIM1)], &TIM1);
    stage.app.update();
    let events = stage
        .app
        .world()
        .resource::<Messages<SchedulerStageEvent>>();
    assert!(events
        .iter_current_update_messages()
        .all(|ev| ev.stage.stage.kind != StageKind::Particle));
}

#[test]
fn a_pass_waits_at_a_second_gate() {
    let lamp = Routine::new()
        .gate(0, FIRST_MINUTE)
        .particle(0, b"on01")
        .gate(0, SECOND_HOUR)
        .particle(0, b"off1");
    let mut stage = Stage::new(&[lamp.build(&TIM1)], &TIM1);
    assert_eq!(stage.run(DAY, 5), [*b"on01"]);
    assert_eq!(stage.run(DAY + 1, 5), [*b"off1"]);
}

#[test]
fn a_called_gated_routine_holds_only_its_own_stages() {
    let init = Routine::new()
        .record(CALL, 0, b"han1")
        .particle(0, b"lamp")
        .build(b"init");
    let han1 = Routine::new()
        .gate(0, FIRST_MINUTE)
        .particle(0, b"fire")
        .build(b"han1");
    let mut stage = Stage::new(&[init, han1], b"init");
    assert_eq!(stage.run(12, 60), [*b"lamp"]);
    assert_eq!(stage.run(DAY, 5), [*b"fire"]);
}

#[test]
fn an_edit_reaches_the_stages_behind_each_gate() {
    let routine = Routine::new()
        .particle(0, b"aaaa")
        .gate(0, FIRST_MINUTE)
        .particle(0, b"bbbb")
        .gate(0, SECOND_HOUR)
        .particle(0, b"cccc")
        .build(&TIM1);
    let mut active =
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&[routine]), &TIM1)
            .expect("the routine flattens");
    let mut seen = Vec::new();
    active.for_each_stage_mut(|timed| {
        if timed.stage.kind == StageKind::Particle {
            seen.push(timed.stage.id);
        }
    });
    assert_eq!(seen, [*b"aaaa", *b"bbbb", *b"cccc"]);
}
