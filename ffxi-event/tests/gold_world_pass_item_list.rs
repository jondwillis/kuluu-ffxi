use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::{DialogRunner, DialogStep};

const ZONE: u16 = 232;
const AMBLEON: u32 = 17_727_573;
const EVENT: u16 = 710;

fn load() -> Option<(EventDat, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(ZONE))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?;
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(ZONE))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    Some((dat, strings))
}

fn next(runner: &mut DialogRunner, choice: Option<u32>, strings: &StringDat) -> DialogStep {
    let mut step = runner.advance(choice, strings);
    for _ in 0..40 {
        step = match step {
            DialogStep::Waiting => runner.tick(3600.0, strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(strings),
            other => return other,
        };
    }
    panic!("stalled: {step:?}");
}

/// Advance the 70th-day invitee event to the Special item list I frame.
fn item_list_params(race: u8) -> Option<Vec<i32>> {
    let (dat, strings) = load()?;
    let block = dat.blocks.iter().find(|b| b.actor == AMBLEON)?;
    let params = vec![12, 0, 0, 0, 2, 746, 2, 0];
    let mut runner = DialogRunner::start(block, EVENT, 0, params)?;
    runner.set_player_race(race);
    let mut step = next(&mut runner, None, &strings);
    for _ in 0..8 {
        let DialogStep::Frame(frame) = step else {
            return None;
        };
        let pick = frame
            .choices
            .iter()
            .position(|choice| {
                choice.contains("Gold World Pass benefits.")
                    || choice.contains("Special item list I.")
            })
            .map(|index| index as u32);
        let is_item_list = frame
            .choices
            .iter()
            .any(|choice| choice.contains("Special item list I."));
        step = next(&mut runner, pick, &strings);
        if is_item_list {
            return match step {
                DialogStep::Frame(list) => Some(list.params),
                _ => None,
            };
        }
    }
    None
}

/// Event 710 branches on the player's race and writes the race's swimsuit
/// pair into message parameters 16 and 17. A Hume male gets the Hume gilet
/// and Hume trunks, a Hume female the Hume top and shorts, and a Galka the
/// Galka gilet and trunks
/// (docs/gold-world-pass-rewards-paired-observations-20261202.json).
#[test]
fn gold_world_pass_item_list_fills_race_swimsuit_params() {
    let Some(hume_male) = item_list_params(1) else {
        return;
    };
    assert_eq!(hume_male.get(16), Some(&14450));
    assert_eq!(hume_male.get(17), Some(&15408));
    let hume_female = item_list_params(2).expect("Hume F item list");
    assert_eq!(hume_female.get(16), Some(&14451));
    assert_eq!(hume_female.get(17), Some(&15409));
    let taru_female = item_list_params(6).expect("Taru F item list");
    assert_eq!(taru_female.get(16), Some(&14471));
    assert_eq!(taru_female.get(17), Some(&15423));
    let mithra = item_list_params(7).expect("Mithra item list");
    assert_eq!(mithra.get(16), Some(&14455));
    assert_eq!(mithra.get(17), Some(&15413));
    let galka = item_list_params(8).expect("Galka item list");
    assert_eq!(galka.get(16), Some(&14456));
    assert_eq!(galka.get(17), Some(&15414));
}
