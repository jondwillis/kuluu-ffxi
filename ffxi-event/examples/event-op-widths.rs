//! Print the event VM width table as JSON for `scripts/event_dat_flag_scan.py`.
//!
//! `fixed[op]` is [`OpMeta::size`]; `sub["op"]["sub"]` is every width
//! [`sub_size`] returns. A sub absent from `sub` has no width, so a walker
//! must stop there rather than fall back to `fixed`.
//!
//! `python3 scripts/cargo.py run -q -p ffxi-event --example event-op-widths`

use ffxi_event::opcode_meta::{sub_size, OpMeta, OPCODE_META};

fn main() {
    let fixed: Vec<String> = OPCODE_META
        .iter()
        .map(|m: &OpMeta| m.size.to_string())
        .collect();
    let mut families = Vec::new();
    for op in 0..OPCODE_META.len() as u8 {
        let subs: Vec<String> = (0..=u8::MAX)
            .filter_map(|sub| sub_size(op, sub).map(|w| format!("\"{sub}\":{w}")))
            .collect();
        if !subs.is_empty() {
            families.push(format!("\"{op}\":{{{}}}", subs.join(",")));
        }
    }
    println!(
        "{{\"fixed\":[{}],\"sub\":{{{}}}}}",
        fixed.join(","),
        families.join(",")
    );
}
