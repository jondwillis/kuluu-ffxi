//! The per-frame ground pass of event actors
//! (docs/event-move2-reground-reference-observations-20261221.json).

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::vm::{OP_ENTITYSPEED, OP_EVENT_FLAG_SNAP_HOLD, OP_YIELD_FOREVER};

const ACTOR: u32 = 0x0100_0001;
const OTHER: u32 = ACTOR + 1;

/// 100 ms at speed operand 100: each step is 1000 event units.
const TICK: f32 = 0.1;
const TRAVEL: f32 = 1000.0;
/// Speed, goal x, goal z, goal height. The goal is 0.1 yalms under [`Ramp::FLOOR`]'s end.
const REFS: [u32; 4] = [100, 10_000, 0, 2_100];

/// A floor whose height changes along x, seen through the recorded downward segment:
/// 2 yalms above the reference height to 50 below it.
struct Ramp {
    base: f32,
    per_yalm: f32,
    queries: AtomicUsize,
}

impl Ramp {
    /// 1.5 yalms under the walk's start, 2.0 at its goal.
    const FLOOR: (f32, f32) = (1.5, 0.05);

    fn new((base, per_yalm): (f32, f32)) -> Arc<Self> {
        Arc::new(Self {
            base,
            per_yalm,
            queries: AtomicUsize::new(0),
        })
    }

    fn height(&self, x: i32) -> i32 {
        ((self.base + self.per_yalm * x as f32 / EVENT_COORD_UNITS) * EVENT_COORD_UNITS).round()
            as i32
    }
}

impl EventGround for Ramp {
    fn ground(&self, x: f32, _z: f32, ref_y: f32) -> Option<f32> {
        self.queries.fetch_add(1, Ordering::Relaxed);
        let floor = self.base + self.per_yalm * x;
        (floor >= ref_y - 2.0 && floor < ref_y + 50.0).then_some(floor)
    }
}

/// Zone collision with a hole under the whole walk.
struct NoFloor;

impl EventGround for NoFloor {
    fn ground(&self, _x: f32, _z: f32, _ref_y: f32) -> Option<f32> {
        None
    }
}

/// `prefix`, then speed refs[0], a walk to x refs[1], z refs[2], height refs[3] and its poll.
fn walk_program(prefix: &[u8], opcode: u8) -> Vec<u8> {
    let mut data = prefix.to_vec();
    data.extend([OP_SPEED, 0, 0x80]);
    data.extend([opcode, 0, 1, 0x80, 2, 0x80, 3, 0x80]);
    data.extend([opcode, 1, OP_YIELD_FOREVER]);
    data
}

fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>, references: Vec<u32>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references,
        event_data: data,
    }
}

/// An event whose non-player actors start at the origin.
fn event(blocks: Vec<EventBlock>) -> EventVm {
    let mut vm = EventVm::start(&blocks[0], 7, 1, vec![]).unwrap();
    vm.set_entity_positions(
        &blocks
            .iter()
            .map(|block| (block.actor, EventPosition::default()))
            .collect(),
    );
    let actor = blocks[0].actor;
    vm.attach_scene(
        Arc::new(EventDat { blocks }),
        actor,
        EventPosition::default(),
    );
    vm
}

fn walker(prefix: &[u8], opcode: u8, refs: [u32; 4]) -> EventVm {
    let data = walk_program(prefix, opcode);
    let mut vm = event(vec![block(ACTOR, data, vec![0], refs.to_vec())]);
    assert_eq!(vm.step(), StepResult::Waiting, "the poll holds the walk");
    vm.take_cues();
    vm
}

fn grounded(mut vm: EventVm, floor: &Arc<Ramp>) -> EventVm {
    vm.set_event_ground(Some(floor.clone()));
    vm
}

/// One host frame: the clock, then the script. Returns the drawn (x, height) of each step.
fn frame(vm: &mut EventVm, dt: f32) -> Vec<(i32, i32)> {
    vm.tick(dt);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.take_cues()
        .iter()
        .filter_map(|cue| match cue {
            EventCue::ActorTransform { position, .. } => Some((position.x, position.y)),
            _ => None,
        })
        .collect()
}

fn frames(vm: &mut EventVm, count: usize) -> Vec<Vec<(i32, i32)>> {
    (0..count).map(|_| frame(vm, TICK)).collect()
}

/// More frames than the walk in [`REFS`] needs, so a comparison covers the arrival too.
const WHOLE_WALK: usize = 14;

#[test]
fn a_move2_step_of_a_hold_clear_actor_starts_from_the_ground_under_it() {
    let floor = Ramp::new(Ramp::FLOOR);
    let mut vm = grounded(walker(&[], OP_CODE_MOVE2, REFS), &floor);
    let mut linear = walker(&[], OP_CODE_MOVE2, REFS);
    let (goal_x, goal_y) = (REFS[1] as i32, REFS[3] as i32);
    let mut x = 0;
    for n in 0..5 {
        let start = floor.height(x);
        let (dx, dy) = ((goal_x - x) as f32, (goal_y - start) as f32);
        let vertical = dy / dx.hypot(dy) * TRAVEL;
        let [(drawn_x, drawn_y)] = frame(&mut vm, TICK)[..] else {
            panic!("frame {n} draws one step");
        };
        assert!(
            (drawn_y - (start + vertical as i32)).abs() <= 1,
            "frame {n}: {drawn_y} vs ground {start} plus {vertical}"
        );
        assert!(drawn_x > x, "frame {n} moves toward the goal");
        x = drawn_x;
        let [(_, linear_y)] = frame(&mut linear, TICK)[..] else {
            panic!("frame {n} draws one linear step");
        };
        assert!(
            drawn_y - linear_y > 300,
            "frame {n}: {drawn_y} vs {linear_y}"
        );
    }
}

#[test]
fn an_actor_that_keeps_its_server_height_walks_the_straight_line() {
    let floor = Ramp::new(Ramp::FLOOR);
    let mut held = grounded(walker(&[], OP_CODE_MOVE2, REFS), &floor);
    held.set_server_height_holds(Arc::new(HashSet::from([ACTOR])));
    let mut plain = walker(&[], OP_CODE_MOVE2, REFS);
    assert_eq!(
        frames(&mut held, WHOLE_WALK),
        frames(&mut plain, WHOLE_WALK)
    );

    // Another actor's latch holds nothing here.
    let mut other = grounded(walker(&[], OP_CODE_MOVE2, REFS), &floor);
    other.set_server_height_holds(Arc::new(HashSet::from([OTHER])));
    let mut clear = grounded(walker(&[], OP_CODE_MOVE2, REFS), &floor);
    let clear = frames(&mut clear, WHOLE_WALK);
    assert_eq!(frames(&mut other, WHOLE_WALK), clear);
    assert_ne!(
        clear,
        frames(&mut walker(&[], OP_CODE_MOVE2, REFS), WHOLE_WALK)
    );
}

#[test]
fn the_0x33_snap_hold_keeps_the_straight_line_until_it_clears() {
    let floor = Ramp::new(Ramp::FLOOR);
    let set = [OP_EVENT_FLAG_SNAP_HOLD, 1];
    let mut held = grounded(walker(&set, OP_CODE_MOVE2, REFS), &floor);
    let mut plain = walker(&[], OP_CODE_MOVE2, REFS);
    assert_eq!(
        frames(&mut held, WHOLE_WALK),
        frames(&mut plain, WHOLE_WALK)
    );

    let set_and_clear = [OP_EVENT_FLAG_SNAP_HOLD, 1, OP_EVENT_FLAG_SNAP_HOLD, 0];
    let mut released = grounded(walker(&set_and_clear, OP_CODE_MOVE2, REFS), &floor);
    let mut clear = grounded(walker(&[], OP_CODE_MOVE2, REFS), &floor);
    assert_eq!(
        frames(&mut released, WHOLE_WALK),
        frames(&mut clear, WHOLE_WALK)
    );
}

/// 0x59 case 5 writes the hold of 0x33 on the actor it names.
#[test]
fn a_snap_hold_set_on_another_actor_holds_that_actors_walk() {
    let walk = |ground: Option<Arc<dyn EventGround>>, set: u8| {
        let mut hold = vec![OP_ENTITYSPEED, 5];
        hold.extend(OTHER.to_le_bytes());
        hold.extend([set, OP_YIELD_FOREVER]);
        let mut vm = event(vec![
            block(ACTOR, hold, vec![0], vec![]),
            block(
                OTHER,
                walk_program(&[], OP_CODE_MOVE2),
                vec![0, 0],
                REFS.to_vec(),
            ),
        ]);
        vm.set_event_ground(ground);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.push_request(OTHER, 8, 1));
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.take_cues();
        frames(&mut vm, WHOLE_WALK)
    };
    let floor = Ramp::new(Ramp::FLOOR);
    let plain = walk(None, 0);
    assert!(plain.iter().flatten().count() > 5, "the other actor walks");
    assert_eq!(walk(Some(floor.clone()), 1), plain);
    assert_ne!(walk(Some(floor), 0), plain);
}

/// Jugner Forest event 31 actor 682: 4.874 on the arrival frame, the ground 4.9582 on the next.
#[test]
fn an_arrived_actor_drops_to_the_ground_on_the_next_frame() {
    let floor = Ramp::new(Ramp::FLOOR);
    let mut vm = grounded(walker(&[], OP_CODE_MOVE2, REFS), &floor);
    let goal = (REFS[1] as i32, REFS[3] as i32);
    let mut frames_to_goal = 0;
    while frame(&mut vm, TICK) != [goal] {
        frames_to_goal += 1;
        assert!(frames_to_goal < WHOLE_WALK, "the walk arrives");
    }
    assert!(vm.scene.as_ref().unwrap().motion.is_none());
    assert_eq!(frame(&mut vm, TICK), [(goal.0, floor.height(goal.0))]);
    assert!(
        frame(&mut vm, TICK).is_empty(),
        "a grounded actor draws no more"
    );
    assert_eq!(
        vm.actor_work_position().unwrap().y,
        floor.height(goal.0),
        "the work height is the ground"
    );
}

/// A goal over the floor is farther than one step from the ground under it, so a walk
/// that regrounds forever never arrives.
#[test]
fn a_goal_above_the_floor_is_reached() {
    const FLOOR_Y: f32 = 4.958;
    // Actor 682 in Jugner Forest: 1.3 yalms per second, 34 ms per event tick.
    const FRAME: f32 = 0.034;
    for (goal_y, limit) in [(4_874, 60), (3_458, 300)] {
        let floor = Ramp::new((FLOOR_Y, 0.0));
        let refs = [13, 1_000, 0, goal_y];
        let mut vm = grounded(walker(&[], OP_CODE_MOVE2, refs), &floor);
        let goal = (1_000, goal_y as i32);
        let mut count = 0;
        while frame(&mut vm, FRAME) != [goal] {
            count += 1;
            assert!(count < limit, "goal height {goal_y}: no arrival");
        }
        assert_eq!(frame(&mut vm, FRAME), [(1_000, floor.height(1_000))]);
    }
}

#[test]
fn a_missed_floor_keeps_the_work_height() {
    let mut missed = walker(&[], OP_CODE_MOVE2, REFS);
    missed.set_event_ground(Some(Arc::new(NoFloor)));
    let mut plain = walker(&[], OP_CODE_MOVE2, REFS);
    let plain = frames(&mut plain, WHOLE_WALK);
    assert_eq!(frames(&mut missed, WHOLE_WALK), plain);
    assert_eq!(
        plain.iter().flatten().last(),
        Some(&(REFS[1] as i32, REFS[3] as i32)),
        "without a floor the actor stays at the goal height"
    );
}

/// The renderer grounds each 0x1F step itself, so the pass publishes nothing for it.
#[test]
fn a_0x1f_walk_draws_the_same_steps_with_and_without_ground() {
    let floor = Ramp::new(Ramp::FLOOR);
    let mut vm = grounded(walker(&[], OP_MOVE, REFS), &floor);
    let mut plain = walker(&[], OP_MOVE, REFS);
    assert_eq!(frames(&mut vm, WHOLE_WALK), frames(&mut plain, WHOLE_WALK));
    assert_eq!(
        vm.actor_work_position().unwrap().y,
        floor.height(REFS[1] as i32),
        "the work height still settles on the ground"
    );
}

/// The host grounds the local player, so the pass must not.
#[test]
fn the_pass_leaves_the_local_player_alone() {
    let floor = Ramp::new(Ramp::FLOOR);
    let program = walk_program(&[], OP_CODE_MOVE2);
    let player = || {
        let mut vm = event(vec![block(
            ZONE_PLAYER_ACTOR,
            program.clone(),
            vec![0],
            REFS.to_vec(),
        )]);
        assert_eq!(vm.step(), StepResult::Waiting);
        vm
    };
    let mut vm = grounded(player(), &floor);
    let mut plain = player();
    for _ in 0..WHOLE_WALK {
        vm.tick(TICK);
        plain.tick(TICK);
        assert_eq!(vm.step(), plain.step());
        assert_eq!(vm.controlled_position(), plain.controlled_position());
    }
    assert_eq!(floor.queries.load(Ordering::Relaxed), 0);
}

/// Zone collision the host cannot answer for, such as under a platform it keeps apart.
struct Unsure;

impl EventGround for Unsure {
    fn ground(&self, _x: f32, _z: f32, _ref_y: f32) -> Option<f32> {
        None
    }

    fn floorless(&self, _x: f32, _z: f32, _ref_y: f32) -> bool {
        false
    }
}

/// The drawn (x, height) of the first 0x1F step of the walk in [`REFS`] from the origin.
fn first_step() -> (i32, i32) {
    frame(&mut walker(&[], OP_MOVE, REFS), TICK)[0]
}

#[test]
fn a_0x1f_step_over_no_floor_is_not_committed() {
    let mut vm = walker(&[], OP_MOVE, REFS);
    vm.set_event_ground(Some(Arc::new(NoFloor)));
    assert_eq!(
        frames(&mut vm, WHOLE_WALK),
        vec![vec![first_step()]; WHOLE_WALK],
        "every step starts from the committed position"
    );
    assert!(vm.scene.as_ref().unwrap().motion.is_some(), "still polled");

    // The floor can load late: the walk then goes on from the drawn step and arrives.
    vm.set_event_ground(Some(Ramp::new(Ramp::FLOOR)));
    let drawn = frames(&mut vm, WHOLE_WALK);
    assert_eq!(
        drawn.iter().flatten().last(),
        Some(&(REFS[1] as i32, REFS[3] as i32))
    );
    assert!(vm.scene.as_ref().unwrap().motion.is_none());
}

/// A climb can leave the floor more than the probe's 2 yalms over the goal height, as
/// on the third leg of Ceizak event 36 actor 17846781.
#[test]
fn a_0x1f_walk_climbs_far_over_its_goal_height() {
    let floor = Ramp::new((0.0, -0.5));
    let mut vm = grounded(walker(&[], OP_MOVE, REFS), &floor);
    let drawn = frames(&mut vm, WHOLE_WALK);
    assert_eq!(
        drawn.iter().flatten().last(),
        Some(&(REFS[1] as i32, REFS[3] as i32))
    );
    assert!(vm.scene.as_ref().unwrap().motion.is_none());
}

/// Only a floor query that knows of no floor holds a walk.
#[test]
fn a_0x1f_walk_arrives_where_the_floor_cannot_decide() {
    let goal = Some((REFS[1] as i32, REFS[3] as i32));
    let arrival = |mut vm: EventVm| frames(&mut vm, WHOLE_WALK).into_iter().flatten().last();
    let with = |prefix: &[u8], ground: Option<Arc<dyn EventGround>>| {
        let mut vm = walker(prefix, OP_MOVE, REFS);
        vm.set_event_ground(ground);
        vm
    };
    assert_eq!(arrival(with(&[], None)), goal, "no collision loaded");
    assert_eq!(arrival(with(&[], Some(Arc::new(Unsure)))), goal, "platform");
    let snap_hold = [OP_EVENT_FLAG_SNAP_HOLD, 1];
    assert_eq!(arrival(with(&snap_hold, Some(Arc::new(NoFloor)))), goal);
    let mut server_held = with(&[], Some(Arc::new(NoFloor)));
    server_held.set_server_height_holds(Arc::new(HashSet::from([ACTOR])));
    assert_eq!(arrival(server_held), goal);
}

#[test]
fn a_placement_ends_the_floorless_hold() {
    const PLACE_X: i32 = 4_000;
    let mut vm = walker(&[], OP_MOVE, REFS);
    vm.set_event_ground(Some(Arc::new(NoFloor)));
    frames(&mut vm, 3);
    let (step_x, height) = first_step();
    vm.actor_state.lock().unwrap().movement.position = Some(EventPosition {
        x: PLACE_X,
        ..EventPosition::default()
    });
    assert_eq!(
        frames(&mut vm, 3),
        vec![vec![(PLACE_X + step_x, height)]; 3]
    );
}

/// A requested task walks in its own interpreter, which must ask the same floor query.
#[test]
fn a_requested_walk_holds_over_no_floor() {
    let mut vm = event(vec![
        block(ACTOR, vec![OP_YIELD_FOREVER], vec![0], vec![]),
        block(OTHER, walk_program(&[], OP_MOVE), vec![0, 0], REFS.to_vec()),
    ]);
    vm.set_event_ground(Some(Arc::new(NoFloor)));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(OTHER, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.take_cues();
    let drawn: Vec<_> = frames(&mut vm, WHOLE_WALK).into_iter().flatten().collect();
    assert!(drawn.len() > 5, "the other actor walks");
    let first = first_step();
    assert!(drawn.iter().all(|&step| step == first), "{drawn:?}");
}
