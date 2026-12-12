//! The Ancestry Moogle race-change scripts decode to their ends with the VM's
//! width rules. A wrong or missing width makes the VM stop or execute operand
//! bytes as opcodes, so the service never reaches its menu.
//!
//! The walk follows every branch from every event entry of the three actor
//! blocks per zone (docs/ancestry-moogle-research-20261202.md section 1). It
//! fails on an opcode or sub-case with no width and on an offset that lands
//! inside an already decoded instruction. The test skips when no install is
//! present.

use std::collections::{BTreeMap, BTreeSet};

use ffxi_dat::event_dat::{EventBlock, EventDat};
use ffxi_event::opcode_meta::{sub_size, OPCODE_META};

/// (zone, [Ancestry Moogle, music worker, Previous_Race actor]).
const ANCESTRY_ACTORS: [(u16, [u32; 3]); 3] = [
    (232, [17727687, 17727688, 17727689]),
    (236, [17744239, 17744240, 17744241]),
    (239, [17756513, 17756514, 17756515]),
];
/// The service and not-eligible event ids per zone, in the same order.
const ANCESTRY_EVENTS: [(u16, [u16; 2]); 3] =
    [(232, [832, 833]), (236, [479, 480]), (239, [579, 580])];

const OP_END: u8 = 0x00;
const OP_GOTO: u8 = 0x01;
const OP_IF: u8 = 0x02;
const OP_CALL: u8 = 0x1A;
const OP_RETURN: u8 = 0x1B;
const OP_EXECEND: u8 = 0x21;
const OP_YIELD_FOREVER: u8 = 0x26;
const OP_BITTEST: u8 = 0x3E;
const OP_ENTITY_VALID: u8 = 0x44;
const OP_RANGE_RECT: u8 = 0x82;
const OP_STRINGOPS: u8 = 0x9D;
const INDEXED_CALL: u8 = 0x07;
const OP_DEPRECATED_END: [u8; 2] = [0xCA, 0xCB];
/// The families the VM dispatches by sub byte alone, where a sub with no
/// width stops the VM rather than falling back to the widest case.
const SUB_DISPATCHED: [u8; 13] = [
    0xB6, 0x75, 0xCC, 0x59, 0x1F, 0xB4, 0x71, 0xAB, 0x7A, 0x9D, 0xB5, 0x5F, 0xAC,
];

fn load(zone: u16) -> Option<EventDat> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(zone))
        .ok()?;
    EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()
}

fn u16_at(data: &[u8], at: usize) -> Result<usize, String> {
    data.get(at..at + 2)
        .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
        .ok_or_else(|| format!("operand at {at:#06x} is past the event data"))
}

/// The decoded walk: instruction start -> width, and each 0x9D case 7 site.
struct Walk {
    widths: BTreeMap<usize, usize>,
    indexed_calls: Vec<usize>,
}

/// Width and successors of the instruction at `pc`.
fn decode(data: &[u8], pc: usize) -> Result<(usize, Vec<usize>), String> {
    let op = *data
        .get(pc)
        .ok_or_else(|| format!("{pc:#06x} is past the event data"))?;
    let sub = data.get(pc + 1).copied().unwrap_or(0);
    let meta = OPCODE_META
        .get(usize::from(op))
        .ok_or_else(|| format!("{pc:#06x}: opcode {op:#04x} is outside the table"))?;
    let width = match sub_size(op, sub) {
        Some(width) => usize::from(width),
        None if SUB_DISPATCHED.contains(&op) => {
            return Err(format!(
                "{pc:#06x}: opcode {op:#04x} sub {sub:#04x} has no width"
            ));
        }
        None => usize::from(meta.size),
    };
    let next = pc + width;
    let successors = match op {
        OP_END | OP_RETURN | OP_EXECEND | OP_YIELD_FOREVER => vec![],
        op if OP_DEPRECATED_END.contains(&op) => vec![],
        OP_GOTO => vec![u16_at(data, pc + 1)?],
        OP_IF => vec![next, u16_at(data, pc + 6)?],
        OP_CALL => vec![next, u16_at(data, pc + 1)?],
        OP_BITTEST | OP_RANGE_RECT => vec![next, u16_at(data, pc + 5)?],
        OP_ENTITY_VALID => vec![next, u16_at(data, pc + 3)?],
        OP_STRINGOPS if sub == INDEXED_CALL => vec![next],
        _ if meta.jumps && !matches!(op, 0x5F | 0x9D | 0xD4) => {
            return Err(format!(
                "{pc:#06x}: jump opcode {op:#04x} is not modelled by this walk"
            ));
        }
        _ => vec![next],
    };
    Ok((width, successors))
}

/// Entries of a 0x9D case 7 table, read up to the lowest callee seen. The
/// tables sit in front of the code they point into, so the lowest callee
/// bounds them; any adjacent table read on the way is also callee offsets.
fn indexed_call_targets(data: &[u8], pc: usize) -> Result<Vec<usize>, String> {
    let table = u16_at(data, pc + 2)?;
    let mut targets = Vec::new();
    let mut end = data.len();
    let mut at = table;
    while at + 2 <= end {
        let target = u16_at(data, at)?;
        if target <= table || target >= data.len() {
            return Err(format!(
                "{pc:#06x}: table entry at {at:#06x} names {target:#06x}"
            ));
        }
        end = end.min(target);
        targets.push(target);
        at += 2;
    }
    if targets.is_empty() {
        return Err(format!("{pc:#06x}: empty call table at {table:#06x}"));
    }
    Ok(targets)
}

fn walk(block: &EventBlock) -> Result<Walk, String> {
    let data = &block.event_data;
    let mut widths = BTreeMap::new();
    let mut indexed_calls = Vec::new();
    let mut pending: Vec<usize> = block
        .event_offsets
        .iter()
        .map(|&o| usize::from(o))
        .collect();
    while let Some(pc) = pending.pop() {
        if widths.contains_key(&pc) {
            continue;
        }
        let (width, successors) = decode(data, pc)?;
        widths.insert(pc, width);
        if data[pc] == OP_STRINGOPS && data[pc + 1] == INDEXED_CALL {
            indexed_calls.push(pc);
            pending.extend(indexed_call_targets(data, pc)?);
        }
        pending.extend(successors);
    }
    let mut covered_to = 0;
    for (&pc, &width) in &widths {
        if pc < covered_to {
            return Err(format!("{pc:#06x} starts inside the instruction before it"));
        }
        covered_to = pc + width;
    }
    Ok(Walk {
        widths,
        indexed_calls,
    })
}

#[test]
fn ancestry_moogle_scripts_decode_to_their_ends() {
    for (zone, actors) in ANCESTRY_ACTORS {
        let Some(dat) = load(zone) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let events = ANCESTRY_EVENTS.iter().find(|(z, _)| *z == zone).unwrap().1;
        let moogle = dat
            .block_for_actor(actors[0])
            .expect("the Ancestry Moogle block");
        for event in events {
            assert!(
                moogle.event_entry_exact(event).is_some(),
                "zone {zone}: the Moogle owns event {event}"
            );
        }
        for actor in actors {
            let block = dat
                .block_for_actor(actor)
                .unwrap_or_else(|| panic!("zone {zone}: actor {actor} has a block"));
            let walk = walk(block).unwrap_or_else(|e| panic!("zone {zone} actor {actor}: {e}"));
            let reached: BTreeSet<u8> =
                walk.widths.keys().map(|&pc| block.event_data[pc]).collect();
            assert!(
                reached.contains(&OP_END)
                    || reached.contains(&OP_EXECEND)
                    || reached.contains(&OP_RETURN)
            );
            if actor == actors[0] {
                // The preview look, the scale and the camera offset are on the walked path.
                let at = |op: u8, sub: u8| {
                    walk.widths
                        .keys()
                        .any(|&pc| block.event_data[pc] == op && block.event_data[pc + 1] == sub)
                };
                assert!(at(0xB6, 0x16), "zone {zone}: 0xB6 0x16 reached");
                assert!(at(0xB6, 0x17), "zone {zone}: 0xB6 0x17 reached");
                assert!(at(0x46, 0x03), "zone {zone}: 0x46 case 3 reached");
                assert_eq!(
                    walk.indexed_calls.len(),
                    2,
                    "zone {zone}: two idle-animation calls"
                );
            }
        }
    }
}
