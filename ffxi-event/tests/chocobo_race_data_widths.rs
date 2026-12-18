//! Chocobo Circuit event 427 (zone 70) reads its race results with opcode 0xBF
//! sub 0x60. That read is 8 bytes wide
//! (docs/chocobo-races-research-20261202.md finding 9). The script then
//! continues straight on, so a linear decode from one result read must land
//! on the next ones. The old fixed width of 10 lands inside the instruction
//! that follows. The test skips when no install is present.

use ffxi_dat::event_dat::EventDat;
use ffxi_event::opcode_meta::{sub_size, OPCODE_META};

/// Chocobo Circuit.
const ZONE: u16 = 70;
/// The result reads of event 427, in its race-results code.
const RESULT_READS: [usize; 4] = [0x0e68, 0x22cd, 0x2300, 0x2333];
const OP_CHOCOBO_RACE_DATA: u8 = 0xBF;
const RESULT_PARAM: u8 = 0x60;

fn load() -> Option<EventDat> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(ZONE))
        .ok()?;
    EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()
}

/// Instruction starts from `from` until one reaches `to`, by the width rules.
fn starts(data: &[u8], from: usize, to: usize) -> Vec<usize> {
    let mut pc = from;
    let mut out = Vec::new();
    while pc < to {
        out.push(pc);
        let op = data[pc];
        let width = sub_size(op, data[pc + 1]).unwrap_or(OPCODE_META[usize::from(op)].size);
        assert!(width > 0, "{pc:#06x}: opcode {op:#04x} has no width");
        pc += usize::from(width);
    }
    out.push(pc);
    out
}

#[test]
fn event_427_result_reads_decode_in_line() {
    let Some(dat) = load() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let block = dat
        .blocks
        .iter()
        .find(|block| {
            block.event_entry_exact(427).is_some()
                && RESULT_READS.iter().all(|&at| {
                    block.event_data.get(at..at + 2) == Some(&[OP_CHOCOBO_RACE_DATA, RESULT_PARAM])
                })
        })
        .expect("a block with event 427 holds the four result reads");
    let data = &block.event_data;
    let walked = starts(data, RESULT_READS[1], RESULT_READS[3]);
    for at in &RESULT_READS[1..] {
        assert!(
            walked.contains(at),
            "{at:#06x} is an instruction start: {walked:x?}"
        );
    }
}
