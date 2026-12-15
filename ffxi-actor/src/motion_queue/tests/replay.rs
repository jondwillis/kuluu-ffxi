use super::*;
use serde_json::Value;
const LIFECYCLE_SHA: &str = "4193cf41f6612778f2d183c5c21d67a944e2bf80aed227143e2a32a6dcbb4f94";
const PRODUCER_SHA: &str = "6c464720296eea11561fc959487e99482a64b7c19bf65007699793714714e4cd";

fn report(variable: &str, sha: &str) -> Value {
    let bytes =
        std::fs::read(std::env::var_os(variable).expect("explicit immutable observation report"))
            .unwrap();
    assert_eq!(ffxi_dat::resource_sha256(&bytes), sha);
    serde_json::from_slice(&bytes).unwrap()
}
fn number(value: &Value, key: &str) -> f32 {
    value[key].as_f64().unwrap() as f32
}
fn phase(value: u64) -> WeightPhase {
    match value {
        0 => WeightPhase::Steady,
        1 => WeightPhase::Ramping,
        2 => WeightPhase::Retiring,
        3 => WeightPhase::RampingAndRetiring,
        _ => panic!("unknown phase"),
    }
}
fn compare(state: MotionNodeState, value: &Value) {
    assert_eq!(state.phase, phase(value["phase"].as_u64().unwrap()));
    assert_eq!(
        state.remaining_loops,
        value["loops"].as_u64().unwrap() as u32 as i32
    );
    for (key, actual) in [
        ("weight", state.sample_weight),
        ("influence", state.influence),
        ("time", state.key_clock),
        ("speed", state.speed),
        ("remaining", state.retirement_remaining),
        ("ramp_remaining", state.ramp_remaining),
        ("slope", state.slope),
        ("out_duration", state.outgoing_duration),
        ("limit", state.clock_limit),
    ] {
        assert!(
            (actual - number(value, key)).abs() <= 1e-5,
            "node {:?} {key}: {actual} != {}",
            state.id,
            value[key]
        );
    }
}
fn controlled_node(value: &Value) -> QueuedMotion {
    QueuedMotion {
        clip: clip("test", 1, 1.0),
        state: MotionNodeState {
            id: MotionNodeId(0),
            clip: DatId::from_str("test"),
            phase: phase(value["phase"].as_u64().unwrap()),
            sample_weight: number(value, "weight"),
            influence: number(value, "influence"),
            key_clock: number(value, "time"),
            speed: number(value, "speed"),
            remaining_loops: value["loops"].as_u64().unwrap() as u32 as i32,
            requested_loops: value["loops"].as_u64().unwrap() as u32 as i32,
            retirement_remaining: number(value, "remaining"),
            ramp_remaining: number(value, "ramp_remaining"),
            slope: number(value, "slope"),
            outgoing_duration: number(value, "out_duration"),
            clock_limit: number(value, "limit"),
            ready: true,
        },
    }
}
struct Assets {
    root: ffxi_dat::archive::DatRoot,
    clips: HashMap<(u32, String), Arc<SkeletonAnimation>>,
    hashes: Value,
}
impl Assets {
    fn new(producer: &Value) -> Self {
        Self {
            root: ffxi_dat::archive::open_test_install().expect("explicit installed DAT root"),
            clips: HashMap::new(),
            hashes: producer["assets"].clone(),
        }
    }
    fn get(&mut self, fid: u32, name: &str) -> Arc<SkeletonAnimation> {
        let key = (fid, name.to_owned());
        if !self.clips.contains_key(&key) {
            let bytes = std::fs::read(self.root.path_of(&self.root.resolve(fid).unwrap())).unwrap();
            assert_eq!(
                ffxi_dat::resource_sha256(&bytes),
                self.hashes[fid.to_string()]["sha256"].as_str().unwrap()
            );
            let dir = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes);
            for animation in dir.collect_animations() {
                self.clips
                    .entry((fid, animation.id.as_str().to_owned()))
                    .or_insert_with(|| Arc::new(animation));
            }
        }
        self.clips[&key].clone()
    }
}
fn events(queue: &mut MotionQueue, removed: &mut Vec<u64>, callbacks: &mut Vec<u32>) {
    for event in queue.drain_events() {
        match event {
            MotionQueueEvent::NodeRemoved { node, .. } => removed.push(node.0),
            MotionQueueEvent::BodyStarted { .. } => callbacks.push(0),
            MotionQueueEvent::BodyCompleted { .. } => callbacks.push(1),
        }
    }
}
fn compare_nodes(queue: &MotionQueue, role_index: usize, values: &Value) {
    let actual: Vec<_> = queue.nodes(role(role_index)).collect();
    let expected = values.as_array().unwrap();
    assert_eq!(actual.len(), expected.len());
    for (node, value) in actual.into_iter().zip(expected) {
        compare(node, value);
    }
}

#[test]
#[ignore = "Requires frozen original lifecycle/producer reports and installed DAT identities"]
fn recorded_queue_states_and_lifecycles() {
    let data = report("KULUU_QUEUE_LIFECYCLE_REPORT", LIFECYCLE_SHA);
    let producer = report("KULUU_LAYER_PRODUCER_REPORT", PRODUCER_SHA);
    let mut assets = Assets::new(&producer);
    let mut scalar = 0;
    let mut timelines = 0;
    for case in data["phase_cases"].as_array().unwrap() {
        let mut node = controlled_node(&case["before"]);
        let alive = node.advance_weight(number(case, "delta").max(1.0));
        assert_eq!(alive, case["alive"].as_bool().unwrap());
        compare(node.state, &case["after"]);
        scalar += 1;
    }
    for case in data["retire_cases"].as_array().unwrap() {
        let mut node = controlled_node(&case["before"]);
        node.schedule_retirement(number(case, "duration"));
        compare(node.state, &case["after"]);
        scalar += 1;
    }
    for case in data["end_once_cases"].as_array().unwrap() {
        let mut node = controlled_node(&case["before"]);
        node.begin_outgoing();
        compare(node.state, &case["after"]);
        scalar += 1;
    }
    for case in data["clock_cases"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(
            5,
            clip(
                "ded0",
                case["extent"].as_u64().unwrap() as usize,
                number(case, "rate"),
            ),
        );
        input.start = MotionStart::KeyClock(number(case, "start"));
        input.speed = number(case, "speed_input");
        input.loops = case["loop_count"].as_i64().unwrap() as i32;
        queue.register(input).unwrap();
        tick(&mut queue, number(case, "delta"));
        compare(one(&queue, 5), &case["after"]);
        scalar += 1;
    }
    for case in data["limit_cases"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(
            5,
            clip(
                case["clip"].as_str().unwrap(),
                case["authored_extent"].as_u64().unwrap() as usize,
                number(case, "rate"),
            ),
        );
        input.start = MotionStart::KeyClock(case["start"].as_f64().unwrap_or(0.0) as f32);
        input.speed = number(case, "speed_input");
        input.loops = case["loop_count"].as_i64().unwrap_or(0) as i32;
        input.clock_limit = number(case, "limit");
        queue.register(input).unwrap();
        tick(&mut queue, number(case, "delta"));
        compare(one(&queue, 5), &case["after"]);
        scalar += 1;
    }
    for case in data["multi_cycle_cases"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(5, assets.get(1572, "cor0"));
        input.speed = number(case, "speed_input");
        input.loops = case["loops_input"].as_i64().unwrap() as i32;
        queue.register(input).unwrap();
        tick(&mut queue, number(case, "delta"));
        compare(one(&queue, 5), &case["after"]);
        scalar += 1;
    }
    for case in data["overlap_timelines"].as_array().unwrap() {
        let role_index = case["role"].as_u64().unwrap() as usize;
        let mut queue = MotionQueue::default();
        let mut removed = Vec::new();
        let mut callbacks = Vec::new();
        for step in case["steps"].as_array().unwrap() {
            let input = &step["input"];
            if input[0] == "request" {
                let mut request = request(role_index, assets.get(1572, input[1].as_str().unwrap()));
                request.incoming_duration = input[2].as_f64().unwrap() as f32;
                queue.register(request).unwrap();
            } else {
                tick(&mut queue, input[1].as_f64().unwrap() as f32);
            }
            events(&mut queue, &mut removed, &mut callbacks);
            compare_nodes(&queue, role_index, &step["nodes"]);
            assert_eq!(
                removed,
                step["removed"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap())
                    .collect::<Vec<_>>()
            );
            for (actual, expected) in queue
                .nodes(role(role_index))
                .zip(step["nodes"].as_array().unwrap())
            {
                assert_eq!(actual.id.0, expected["ordinal"].as_u64().unwrap());
            }
        }
        queue.clear();
        queue.clear();
        events(&mut queue, &mut removed, &mut callbacks);
        assert_eq!(removed.len(), case["freed"].as_u64().unwrap() as usize);
        assert_eq!(
            callbacks,
            case["callbacks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect::<Vec<_>>()
        );
        assert!(assets
            .clips
            .values()
            .all(|clip| Arc::strong_count(clip) == 1));
        timelines += 1;
    }
    for case in data["readiness_timelines"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let first = queue
            .register(request(5, assets.get(1572, "idl0")))
            .unwrap();
        let second = queue
            .register(request(5, assets.get(1572, "ded0")))
            .unwrap();
        let clocks = case["guard"] == "resource_not_ready";
        if clocks {
            queue.set_ready(first, false);
            queue.set_ready(second, false);
        }
        for expected in case["blocked_steps"].as_array().unwrap() {
            queue
                .update(OriginalMotionDelta::new(1.0).unwrap(), clocks)
                .unwrap();
            compare_nodes(&queue, 5, expected);
        }
        queue.set_ready(second, true);
        tick(&mut queue, 1.0);
        compare_nodes(&queue, 5, &case["restored"]);
        timelines += 1;
    }
    for case in data["outgoing_timelines"].as_array().unwrap() {
        let role_index = case["role"].as_u64().unwrap() as usize;
        let mut queue = MotionQueue::default();
        let mut input = request(role_index, assets.get(1572, "ded0"));
        input.start = MotionStart::KeyClock(25.75);
        input.loops = 1;
        input.outgoing_duration = number(case, "duration");
        queue.register(input).unwrap();
        tick(&mut queue, 1.0);
        compare(one(&queue, role_index), &case["completed"]);
        for expected in case["outgoing_updates"].as_array().unwrap() {
            tick(&mut queue, 1.0);
            compare_nodes(&queue, role_index, expected);
        }
        let mut removed = Vec::new();
        let mut callbacks = Vec::new();
        events(&mut queue, &mut removed, &mut callbacks);
        assert_eq!(removed.len(), case["removed"].as_u64().unwrap() as usize);
        assert_eq!(
            callbacks,
            case["callbacks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect::<Vec<_>>()
        );
        timelines += 1;
    }
    for case in data["completion_during_retirement"].as_array().unwrap() {
        let role_index = case["role"].as_u64().unwrap() as usize;
        let mut queue = MotionQueue::default();
        let mut old = request(role_index, assets.get(1572, "ded0"));
        old.start = MotionStart::KeyClock(25.5);
        old.loops = 1;
        old.outgoing_duration = 8.0;
        queue.register(old).unwrap();
        tick(&mut queue, 1.0);
        queue
            .register(request(role_index, assets.get(1572, "idl0")))
            .unwrap();
        for expected in case["updates"].as_array().unwrap() {
            tick(&mut queue, 1.0);
            compare_nodes(&queue, role_index, expected);
        }
        let mut removed = Vec::new();
        let mut callbacks = Vec::new();
        events(&mut queue, &mut removed, &mut callbacks);
        assert_eq!(
            callbacks,
            case["callbacks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect::<Vec<_>>()
        );
        timelines += 1;
    }
    for case in data["two_key_gates"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(5, assets.get(1572, "idl1"));
        input.start = MotionStart::KeyClock(0.25);
        input.speed = 0.0;
        let id = queue.register(input).unwrap();
        let clocks = case["guard"] == "resource_not_ready";
        if clocks {
            queue.set_ready(id, false);
        }
        for _ in 0..2 {
            queue
                .update(OriginalMotionDelta::new(1.0).unwrap(), clocks)
                .unwrap();
            assert_eq!(one(&queue, 5).key_clock, number(case, "held_clock"));
        }
        queue.set_ready(id, true);
        tick(&mut queue, 1.0);
        assert_eq!(one(&queue, 5).key_clock, number(case, "restored_clock"));
        timelines += 1;
    }
    assert_eq!(scalar, 3258);
    assert_eq!(timelines, 49);
    eprintln!("PASS {scalar} original scalar contexts and {timelines} lifecycle sequences");
}

#[test]
#[ignore = "Requires frozen original producer report and installed DAT identities"]
fn recorded_registration_clocks_and_alignment() {
    let data = report("KULUU_LAYER_PRODUCER_REPORT", PRODUCER_SHA);
    let mut assets = Assets::new(&data);
    let mut checked = 0;
    for case in data["registration"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        if let Some(index) = case["effective_role"].as_u64() {
            queue
                .register(request(
                    index as usize,
                    assets.get(
                        case["file_id"].as_u64().unwrap() as u32,
                        case["clip"].as_str().unwrap(),
                    ),
                ))
                .unwrap();
            for role_index in 0..7 {
                compare_nodes(&queue, role_index, &case["state"][role_index]);
            }
        } else {
            assert!(
                MotionRole::try_from(case["requested_role"].as_u64().unwrap() as usize).is_err()
            );
        }
        checked += 1;
    }
    for case in data["parameters"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(5, assets.get(1572, "idl0"));
        input.start = MotionStart::KeyClock(2.0);
        input.influence = number(case, "influence");
        input.incoming_duration = number(case, "ramp_remaining");
        queue.register(input).unwrap();
        compare(one(&queue, 5), case);
        checked += 1;
    }
    for case in data["clocks"].as_array().unwrap() {
        let asset = assets.get(
            case["file_id"].as_u64().unwrap() as u32,
            case["clip"].as_str().unwrap(),
        );
        let index = asset.id.final_digit().unwrap() as usize;
        let mut queue = MotionQueue::default();
        let mut input = request(index, asset);
        input.speed = number(case, "speed");
        queue.register(input).unwrap();
        tick(&mut queue, number(case, "delta_input"));
        assert!((one(&queue, index).key_clock - number(case, "clock")).abs() <= 1e-5);
        checked += 1;
    }
    for case in data["alignment"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        queue
            .register(request(0, assets.get(1572, "idl0")))
            .unwrap();
        for _ in 0..10 {
            tick(&mut queue, 1.0);
        }
        let mut input = request(0, assets.get(1572, "ded0"));
        input.start = if case["exact_time"].as_bool().unwrap() {
            MotionStart::KeyClock(number(case, "requested_start"))
        } else {
            MotionStart::Aligned
        };
        queue.register(input).unwrap();
        let actual = queue.nodes(role(0)).last().unwrap().key_clock;
        assert!(
            (actual - number(case, "new_clock")).abs() <= 1e-5,
            "{actual} != {}",
            case["new_clock"]
        );
        checked += 1;
    }
    for case in data["alignment_sweep"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        queue
            .register(request(
                5,
                assets.get(
                    case["old_file"].as_u64().unwrap() as u32,
                    case["old_clip"].as_str().unwrap(),
                ),
            ))
            .unwrap();
        for _ in 0..3 {
            tick(&mut queue, 1.0);
        }
        let mut input = request(
            5,
            assets.get(
                case["new_file"].as_u64().unwrap() as u32,
                case["new_clip"].as_str().unwrap(),
            ),
        );
        input.start = MotionStart::Aligned;
        input.incoming_duration = number(case, "fade");
        input.speed = number(case, "speed");
        queue.register(input).unwrap();
        let actual = queue.nodes(role(5)).last().unwrap().key_clock;
        assert!(
            (actual - number(case, "new_clock")).abs() <= 1e-5,
            "{actual} != {}",
            case["new_clock"]
        );
        checked += 1;
    }
    for case in data["loop_counts"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(5, assets.get(1572, "ded0"));
        input.loops = case["requested"].as_i64().unwrap() as i32;
        queue.register(input).unwrap();
        assert_eq!(
            one(&queue, 5).remaining_loops,
            case["stored_signed"].as_i64().unwrap() as i32
        );
        tick(&mut queue, 1.0);
        assert!((one(&queue, 5).key_clock - number(case, "clock_after_tick")).abs() <= 1e-5);
        checked += 1;
    }
    for case in data["frame_limit_cases"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(5, assets.get(1572, "ded0"));
        input.loops = 1;
        input.clock_limit = number(case, "requested_limit");
        queue.register(input).unwrap();
        for _ in 0..case["completion_tick"].as_u64().unwrap() {
            tick(&mut queue, 1.0);
        }
        let state = one(&queue, 5);
        assert_eq!(state.remaining_loops, -1);
        assert!((state.key_clock - number(case, "held_key_clock")).abs() <= 1e-5);
        checked += 1;
    }
    for case in data["reverse_cases"].as_array().unwrap() {
        let mut queue = MotionQueue::default();
        let mut input = request(5, assets.get(1572, "ded0"));
        input.speed = -1.0;
        input.loops = if case["loops"] == 0 { 0 } else { 1 };
        queue.register(input).unwrap();
        tick(&mut queue, 1.0);
        compare(one(&queue, 5), case);
        checked += 1;
    }
    assert_eq!(checked, 268);
    eprintln!("PASS {checked} resolved registration, clock, alignment and finite-count contexts");
}
