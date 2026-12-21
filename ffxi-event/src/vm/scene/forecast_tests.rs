use super::*;
use crate::vm::{ForecastResource, OP_END, OP_GETWEATHER, OP_WAIT};
use ffxi_dat::weather::{
    WeatherForecast, FORECAST_BYTES_PER_HEAD, FORECAST_HEADS_HIGH, FORECAST_HEADS_LOW,
};

const ACTOR: u32 = 0x0100_0001;
const OTHER: u32 = ACTOR + 1;

fn block(actor: u32, event_data: Vec<u8>, references: Vec<u32>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7, 7],
        event_offsets: vec![0, 0],
        references,
        event_data,
    }
}

fn controller(program: Vec<u8>, references: Vec<u32>, child: Option<EventBlock>) -> EventVm {
    let root = block(ACTOR, program, references);
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    let mut blocks = vec![root];
    blocks.extend(child);
    vm.attach_scene(
        Arc::new(EventDat { blocks }),
        ACTOR,
        EventPosition::default(),
    );
    vm
}

fn forecast(low: u8, high: u8) -> Arc<WeatherForecast> {
    Arc::new(WeatherForecast::from_parts(
        [0; FORECAST_HEADS_LOW],
        vec![low; FORECAST_BYTES_PER_HEAD],
        [0; FORECAST_HEADS_HIGH],
        vec![high; FORECAST_BYTES_PER_HEAD],
    ))
}

fn request() -> Vec<u8> {
    vec![OP_GETWEATHER, 0, 0, 0x80]
}

fn read() -> Vec<u8> {
    vec![OP_GETWEATHER, 1, 0, 0x80, 1, 0x80]
}

fn child_holds_result(vm: &mut EventVm) -> bool {
    vm.with_child_vm(OTHER, 0, |child| {
        matches!(child.forecast, ForecastResource::Ready { .. })
    })
}

fn root_holds_result(vm: &EventVm) -> bool {
    matches!(vm.forecast, ForecastResource::Ready { .. })
}

fn hold() -> Vec<u8> {
    vec![OP_WAIT, 1, 0x80]
}

fn two_tasks(root: Vec<u8>, child: Vec<u8>) -> EventVm {
    let mut vm = controller(root, vec![0, 0], Some(block(OTHER, child, vec![100, 0])));
    vm.set_weather_forecast(forecast(11, 22));
    assert!(vm.push_request(OTHER, 8, 1));
    vm
}

fn program(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out: Vec<u8> = parts.concat();
    out.push(OP_END);
    out
}

#[test]
fn forecast_overlapping_tasks_each_read_only_their_own_request() {
    let mut vm = two_tasks(
        program(&[request(), read()]),
        program(&[request(), hold(), read()]),
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(root_holds_result(&vm));
    assert!(child_holds_result(&mut vm));
    vm.work_zone.lock().unwrap().fill(99);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.work_zone(2), 11, "root reads its own low-bank result");
    assert!(!root_holds_result(&vm));
    assert!(
        child_holds_result(&mut vm),
        "the root's read left the child's result"
    );
    vm.tick(1.0 / 60.0);
    for _ in 0..3 {
        vm.step();
    }
    assert_eq!(vm.work_zone(2), 22, "child reads its own high-bank result");
}

#[test]
fn forecast_read_without_own_request_never_consumes_another_task() {
    let mut vm = two_tasks(program(&[request(), hold(), read()]), program(&[read()]));
    vm.work_zone.lock().unwrap().fill(99);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(
        root_holds_result(&vm),
        "the child's read left the root's result"
    );
    assert_eq!(vm.work_zone(2), 99, "an unrequested read writes nothing");
    vm.tick(1.0 / 60.0);
    for _ in 0..3 {
        vm.step();
    }
    assert_eq!(vm.work_zone(2), 11, "the owner still reads its result");
}

#[test]
fn forecast_three_request_read_pairs_each_complete_once() {
    let mut vm = controller(
        program(&[request(), read(), request(), read(), request(), read()]),
        vec![0, 0],
        None,
    );
    vm.set_weather_forecast(forecast(11, 22));
    for _ in 0..3 {
        vm.work_zone.lock().unwrap().fill(99);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.work_zone(2), 99, "the request tick never reads");
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.work_zone(2), 11);
    }
}

#[test]
fn forecast_child_retirement_releases_only_its_own_result() {
    let mut vm = two_tasks(program(&[request(), hold(), read()]), program(&[request()]));
    let old = forecast(11, 22);
    let weak = Arc::downgrade(&old);
    vm.set_weather_forecast(old);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.set_weather_forecast(forecast(33, 44));
    assert!(weak.upgrade().is_some(), "the root still owns its result");
    vm.tick(1.0 / 60.0);
    for _ in 0..3 {
        vm.step();
    }
    assert_eq!(vm.work_zone(2), 11, "root's result survives the child");
    assert!(weak.upgrade().is_none());
}

#[test]
fn forecast_teardown_releases_every_task_result_once() {
    for action in ["cancel", "complete"] {
        let mut vm = two_tasks(
            program(&[request(), vec![OP_WAIT, 9, 0x80]]),
            program(&[request(), vec![OP_WAIT, 9, 0x80]]),
        );
        let old = forecast(11, 22);
        let weak = Arc::downgrade(&old);
        vm.set_weather_forecast(old);
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.set_weather_forecast(forecast(33, 44));
        assert!(weak.upgrade().is_some());
        if action == "cancel" {
            vm.force_cancel();
        } else {
            vm.request_completion(true);
            for _ in 0..4 {
                vm.step();
            }
            assert!(vm.acknowledge_completion());
        }
        assert!(weak.upgrade().is_none(), "{action} releases both results");
    }
}

#[test]
fn forecast_snapshot_releases_on_consumption_replacement_and_cancellation() {
    for action in ["consume", "replace", "cancel", "complete"] {
        let mut program = request();
        program.extend(if action == "replace" {
            request()
        } else {
            read()
        });
        program.push(OP_END);
        let mut vm = controller(program, vec![0, 0], None);
        let old = forecast(11, 22);
        let weak = Arc::downgrade(&old);
        vm.set_weather_forecast(old);
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.set_weather_forecast(forecast(33, 44));
        assert!(
            weak.upgrade().is_some(),
            "request retains its original cache snapshot"
        );
        match action {
            "consume" | "replace" => {
                assert_eq!(vm.step(), StepResult::Waiting);
            }
            "cancel" => vm.force_cancel(),
            "complete" => {
                vm.request_completion(true);
                for _ in 0..4 {
                    vm.step();
                }
                assert!(vm.completion_result().is_some());
                assert!(vm.acknowledge_completion());
            }
            _ => unreachable!(),
        }
        assert!(
            weak.upgrade().is_none(),
            "{action} releases the request snapshot"
        );
        if action == "consume" {
            assert_eq!(vm.work_zone(2), 11);
        }
    }
}

#[test]
fn forecast_repeated_and_malformed_reads_never_reuse_consumed_bytes() {
    for (region, day) in [(0, 0), (300, 0), (u32::MAX, 0), (0, u32::MAX)] {
        let mut program = request();
        program.extend(read());
        program.extend(read());
        program.push(OP_END);
        let mut vm = controller(program, vec![0, day], None);
        vm.set_weather_forecast(forecast(11, 22));
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.references[0] = region;
        assert_eq!(vm.step(), StepResult::Waiting);
        let expected = if region == 0 && day == 0 { 11 } else { 0 };
        assert_eq!(vm.work_zone(2), expected);
        vm.work_zone.lock().unwrap()[2] = 99;
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.work_zone(2), 99);
        assert!(matches!(vm.forecast, ForecastResource::Unavailable));
    }
}

#[test]
fn forecast_missing_selected_bank_rejects_without_disabling_other_data() {
    for region in [100, u32::MAX] {
        let mut program = request();
        program.extend(read());
        program.push(OP_END);
        let mut vm = controller(program, vec![region, 0], None);
        vm.set_weather_forecast(Arc::new(WeatherForecast::from_parts(
            [0; FORECAST_HEADS_LOW],
            vec![11; 3],
            [0; FORECAST_HEADS_HIGH],
            Vec::new(),
        )));
        vm.set_task_wait_remaining(37.0);
        vm.work_zone.lock().unwrap().fill(99);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 10);
        assert_eq!(vm.task_wait_remaining(), 37.0);
        assert_eq!(vm.work_zone(2), 99);
        assert_eq!(vm.step(), StepResult::Idle);
    }
}
